//! What the signed-in user's security level does not allow, as the menus leave it out (S23,
//! mock `home.auditor`).
//!
//! The product's pages on security levels and on data security (read 2026-11-28) say what a
//! level may do but not whether a disallowed entry is hidden, greyed or refused when chosen.
//! We hide voucher entry of every voucher type the level may not create: the sidebar's Enter
//! rows, the palette's rows, the voucher keys and Home's New sale (PARITY-GAPS, DELIBERATE
//! "sources silent"). The API still refuses the save on its own (`Api::guard_facility`), so
//! hiding is only the menus' courtesy, never the rule.
//!
//! The shell reads the hidden kinds on the worker with each books fetch and keeps them here for
//! the frame's drawing, which has no context to ask.

use std::cell::RefCell;

use ledgerly_api::security::{Action as Access, Facility};
use ledgerly_model::BaseVoucherKind;

use crate::keymap::Action;
use crate::worker::{ApiWorker, Ticket};

thread_local! {
    static HIDDEN: RefCell<Vec<BaseVoucherKind>> = const { RefCell::new(Vec::new()) };
}

/// The voucher kinds the menus offer to enter, in the sidebar's order.
const ENTERED: [BaseVoucherKind; 8] = [
    BaseVoucherKind::Sales,
    BaseVoucherKind::Purchase,
    BaseVoucherKind::Receipt,
    BaseVoucherKind::Payment,
    BaseVoucherKind::Contra,
    BaseVoucherKind::Journal,
    BaseVoucherKind::CreditNote,
    BaseVoucherKind::DebitNote,
];

/// Sets the voucher kinds whose entry the menus leave out.
pub fn set_hidden(kinds: Vec<BaseVoucherKind>) {
    HIDDEN.with(|h| *h.borrow_mut() = kinds);
}

/// The voucher kinds whose entry the menus leave out.
#[must_use]
pub fn hidden() -> Vec<BaseVoucherKind> {
    HIDDEN.with(|h| h.borrow().clone())
}

/// Whether entry of a new `kind` voucher is left out of the menus.
#[must_use]
pub fn entry_hidden(kind: BaseVoucherKind) -> bool {
    HIDDEN.with(|h| h.borrow().contains(&kind))
}

/// The voucher kind a command enters, if it enters one.
#[must_use]
pub fn action_kind(action: Action) -> Option<BaseVoucherKind> {
    match action {
        Action::NewContra => Some(BaseVoucherKind::Contra),
        Action::NewPayment => Some(BaseVoucherKind::Payment),
        Action::NewReceipt => Some(BaseVoucherKind::Receipt),
        Action::NewJournal => Some(BaseVoucherKind::Journal),
        Action::NewSales => Some(BaseVoucherKind::Sales),
        Action::NewPurchase => Some(BaseVoucherKind::Purchase),
        Action::NewCreditNote => Some(BaseVoucherKind::CreditNote),
        Action::NewDebitNote => Some(BaseVoucherKind::DebitNote),
        Action::NewStockJournal => Some(BaseVoucherKind::StockJournal),
        Action::NewDeliveryNote => Some(BaseVoucherKind::DeliveryNote),
        Action::NewReceiptNote => Some(BaseVoucherKind::ReceiptNote),
        Action::NewRejectionIn => Some(BaseVoucherKind::RejectionIn),
        Action::NewRejectionOut => Some(BaseVoucherKind::RejectionOut),
        Action::NewPhysicalStock => Some(BaseVoucherKind::PhysicalStock),
        Action::NewSalesOrder => Some(BaseVoucherKind::SalesOrder),
        Action::NewPurchaseOrder => Some(BaseVoucherKind::PurchaseOrder),
        Action::OtherVouchers
        | Action::ChangePeriod
        | Action::SwitchCompany
        | Action::CompanyFeatures
        | Action::Configure
        | Action::Help
        | Action::Back
        | Action::OpenPalette
        | Action::SwitchPalette
        | Action::NewTab
        | Action::CloseTab
        | Action::Save
        | Action::CreateMaster
        | Action::AlterMaster
        | Action::MoreDetails
        | Action::DeleteLine
        | Action::SwitchSide
        | Action::DeleteVoucher
        | Action::CancelVoucher
        | Action::DuplicateVoucher
        | Action::InsertVoucher
        | Action::Undo
        | Action::ToggleDetail
        | Action::Print
        | Action::Export
        | Action::Email
        | Action::ImportFile
        | Action::NextRegion => None,
    }
}

/// Whether the menus leave `action` out: it enters a voucher kind the level may not create.
#[must_use]
pub fn action_hidden(action: Action) -> bool {
    action_kind(action).is_some_and(entry_hidden)
}

/// Reads, on the worker, the voucher kinds the signed-in user may not create: a kind is hidden
/// when the level refuses creating its first active voucher type (the one the menus open), or
/// when the company has none to refuse. With security control off nothing is hidden.
pub fn fetch(worker: &ApiWorker) -> Ticket<Vec<BaseVoucherKind>> {
    worker.run(|api| {
        if !api.security_enabled() {
            return Vec::new();
        }
        let Ok(ledgerly_core::Outcome::Value(books)) = api.books() else {
            // A level that may not read the books enters nothing either.
            return ENTERED.to_vec();
        };
        ENTERED
            .into_iter()
            .filter(|kind| {
                books
                    .masters
                    .voucher_types
                    .values()
                    .find(|t| t.base == *kind && t.active)
                    .is_none_or(|t| !api.may(Facility::VoucherType(t.id), Access::Create))
            })
            .collect()
    })
}
