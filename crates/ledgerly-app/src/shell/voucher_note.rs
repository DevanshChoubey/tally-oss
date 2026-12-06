//! The one notice every voucher type gives after a save (UX review F-08), and Page Up.
//!
//! The notice is the engine's account of the voucher it stored: the type, the number, the party
//! and the day book's amount. It offers Open, not Undo: the product keeps no undo of a saved
//! voucher; it opens "the previously saved master or voucher" with Page Up
//! (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-12-05), and
//! cancels it with Alt+X or deletes it with Alt+D from the voucher or a report (the voucher view and
//! the day book).

use ledgerly_api::SavedVoucher;
use ledgerly_core::{Outcome, VoucherId};

use super::Shell;
use super::chrome::ChromeCmd;
use super::stack::ScreenStack;
use super::submit::{self, VoucherNote};
use crate::i18n::Tr;
use crate::palette::PaletteMode;
use crate::screens::report_view::VoucherViewScreen;

/// "Sales SI/0418 · Shree Ganesh Traders · ₹12,980.00": the parts the voucher has, and no others. A
/// voucher with no accounting lines (a stock journal, an order) has no amount, so none is shown.
pub(super) fn voucher_words(v: &SavedVoucher) -> String {
    let name = match &v.number {
        Some(number) => format!("{} {number}", v.type_name),
        None => v.type_name.clone(),
    };
    let amount = match &v.amount {
        Outcome::Value(paise) => Some(format!("\u{20b9}{}", crate::ui::format::amount(*paise))),
        Outcome::Unsupported(_) => None,
    };
    [Some(name), v.party.clone(), amount]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
}

/// The notice's words for `note`, and the voucher Open shows (a deleted one is gone).
fn notice_of(note: &VoucherNote, tr: &Tr) -> (String, Option<VoucherId>) {
    match note {
        VoucherNote::Saved(v) => (
            tr.tf("voucher.note.saved", &[("voucher", &voucher_words(v))]),
            Some(v.id),
        ),
        VoucherNote::SavedUnread(id) => (tr.t("voucher.note.saved_unread"), Some(*id)),
        VoucherNote::Altered(v) => (
            tr.tf("voucher.note.altered", &[("voucher", &voucher_words(v))]),
            Some(v.id),
        ),
        VoucherNote::Cancelled(v) => (
            tr.tf("voucher.note.cancelled", &[("voucher", &voucher_words(v))]),
            Some(v.id),
        ),
        VoucherNote::Deleted(v) => (
            tr.tf("voucher.note.deleted", &[("voucher", &voucher_words(v))]),
            None,
        ),
    }
}

impl Shell {
    /// Shows the notice for a voucher the worker saved, cancelled or deleted since the last frame.
    pub(super) fn take_voucher_note(&mut self) {
        let Some(note) = submit::take_voucher_note() else {
            return;
        };
        let epoch = self.app_ctx.company_epoch();
        let (text, open) = notice_of(&note, &self.tr);
        match (&note, open) {
            (_, Some(id)) => self.last_voucher = Some((epoch, id)),
            (VoucherNote::Deleted(v), None) if self.last_voucher == Some((epoch, v.id)) => {
                self.last_voucher = None;
            }
            (_, None) => {}
        }
        self.notice = Some(text);
        // Two vouchers alike in every word are still two saves: the notice starts its time again.
        self.notice_born = None;
        self.notice_action =
            open.map(|id| (self.tr.t("voucher.note.open"), ChromeCmd::OpenVoucher(id)));
    }

    /// Page Up on a screen that enters vouchers opens the voucher saved last: the last one saved
    /// since this company was opened, else the newest in the books.
    pub(super) fn last_voucher_cmd(&mut self, ui: &egui::Ui) -> Option<ChromeCmd> {
        let enters = self
            .tabs
            .active_stack_mut()
            .and_then(ScreenStack::top_mut)
            .is_some_and(|screen| screen.enters_vouchers());
        if !enters || !ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::PageUp)) {
            return None;
        }
        // Voucher ids repeat from company to company, so one noted under another company is not
        // this company's voucher (UX review F-01).
        let epoch = self.app_ctx.company_epoch();
        let noted = self
            .last_voucher
            .filter(|(e, _)| *e == epoch)
            .map(|(_, id)| id);
        let newest = || {
            let books = self.app_ctx.books.as_ref()?;
            books.vouchers.keys().next_back().copied()
        };
        Some(match noted.or_else(newest) {
            Some(id) => ChromeCmd::OpenVoucher(id),
            None => ChromeCmd::Say(self.tr.t("voucher.note.none")),
        })
    }

    /// Opens voucher `id` on top of the active tab.
    pub(super) fn open_voucher(&mut self, id: VoucherId) {
        self.notice = None;
        self.notice_action = None;
        if let Some(stack) = self.tabs.active_stack_mut() {
            stack.open_screen(Box::new(VoucherViewScreen::new(id)), PaletteMode::OnTop);
        }
    }

    /// Takes the notice about a voucher of a company that is no longer open off the screen.
    pub(super) fn forget_voucher_note(&mut self) {
        if let Some((_, ChromeCmd::OpenVoucher(_))) = &self.notice_action {
            self.notice = None;
            self.notice_action = None;
        }
    }
}
