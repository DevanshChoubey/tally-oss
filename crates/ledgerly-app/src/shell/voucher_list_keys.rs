//! Insert (Alt+I), add (Alt+A) and duplicate (Alt+2) a voucher from a list (round s102).
//!
//! The product's pages give the keys: Alt+I "To insert a voucher in a report", Alt+2 "To create an
//! entry in the report, by duplicating a voucher" and Alt+A "To add a voucher in a report"
//! (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-12-20). Each opens
//! the entry screen for the voucher under the cursor; nothing is written until the voucher is
//! saved there, and Esc leaves the books as they were. What the engine refuses is said in the
//! notice, with its reason.

use egui::Ui;
use ledgerly_core::{FinancialYear, Outcome, VoucherId};
use ledgerly_model::Books;

use super::Shell;
use super::stack::ScreenStack;
use crate::keymap::Action;
use crate::screens::voucher_entry::{OpenError, VoucherEntryScreen};

/// Which of the three keys was pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Make {
    /// Alt+I: a voucher that takes the place of the one under the cursor.
    Insert,
    /// Alt+A: a new voucher on the day of the one under the cursor.
    Add,
    /// Alt+2: a copy of the one under the cursor.
    Duplicate,
}

/// The entry screen `make` opens for stored voucher `id`.
fn open_for(
    books: &Books,
    id: VoucherId,
    fy: FinancialYear,
    make: Make,
) -> Result<Outcome<VoucherEntryScreen>, OpenError> {
    let stored = books
        .vouchers
        .get(&id)
        .ok_or(OpenError::UnknownVoucher(id))?;
    match make {
        Make::Insert => VoucherEntryScreen::insert_before(books, id, fy),
        Make::Add => VoucherEntryScreen::add_on(books, stored.type_id, fy, stored.date),
        Make::Duplicate => match ledgerly_api::duplicate_in(books, stored, None) {
            Ok(Outcome::Value(copy)) => VoucherEntryScreen::duplicate(books, &copy, fy),
            Ok(Outcome::Unsupported(u)) => Ok(Outcome::Unsupported(u)),
            Err(e) => Ok(Outcome::unsupported("duplicating a voucher", e.to_string())),
        },
    }
}

/// The engine's reason as a sentence: a capital first and a full stop last.
fn sentence(why: &str) -> String {
    let mut chars = why.chars();
    let mut out: String = chars
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    out.push_str(chars.as_str());
    if !out.ends_with('.') {
        out.push('.');
    }
    out
}

impl Shell {
    /// Alt+I, Alt+A or Alt+2 with a voucher under the cursor opens the entry screen for it.
    pub(super) fn list_voucher_keys(&mut self, ui: &mut Ui) {
        let Some(id) = self
            .tabs
            .active_stack_mut()
            .and_then(ScreenStack::top_mut)
            .and_then(|screen| screen.voucher_under_cursor())
        else {
            return;
        };
        let keymap = &self.keymap;
        let make = ui.input_mut(|i| {
            if keymap.consume_action(i, Action::InsertVoucher) {
                Some(Make::Insert)
            } else if keymap.consume_action(i, Action::AddVoucher) {
                Some(Make::Add)
            } else if keymap.consume_action(i, Action::DuplicateVoucher) {
                Some(Make::Duplicate)
            } else {
                None
            }
        });
        let (Some(make), Some(books)) = (make, self.app_ctx.books.as_ref()) else {
            return;
        };
        let fy = FinancialYear {
            start: books.company.fy_start,
        };
        let opened = open_for(books, id, fy, make);
        self.notice_action = None;
        match opened {
            Ok(Outcome::Value(screen)) => {
                self.notice = None;
                if let Some(stack) = self.tabs.active_stack_mut() {
                    stack.push(Box::new(screen));
                }
            }
            Ok(Outcome::Unsupported(u)) => self.notice = Some(sentence(&u.reason)),
            Err(e) => self.notice = Some(sentence(&e.to_string())),
        }
    }
}
