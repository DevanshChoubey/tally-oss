//! Alt+C on a voucher's field: the master's own create form, drawn on top of the voucher, which
//! gets the new master back in that field (`design/mock-v2/index.html`: "The form opens on top and
//! returns with it selected").
//!
//! TallyPrime documents it as "To create another master on the fly while creating masters and
//! vouchers" (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-12-05).

use egui::Ui;
use ledgerly_api::CreatedId;
use ledgerly_core::{GodownId, LedgerId, StockItemId};
use ledgerly_model::Books;

use super::masters::{MasterKind, MastersScreen};
use crate::i18n::Tr;
use crate::screen::KeyHint;
use crate::{AppCtx, Screen};

/// A create form on top of a voucher.
pub(crate) struct CreateOnTop {
    form: MastersScreen,
    /// What the engine made. The form stays until the books hold it, so the voucher never names a
    /// master its own lists do not have.
    made: Option<CreatedId>,
}

/// What the form on top came to this frame.
pub(crate) enum OnTop {
    /// It is still open.
    Open,
    /// This ledger was created.
    Ledger(LedgerId, String),
    /// This stock item was created.
    Item(StockItemId, String),
    /// This godown was created.
    Godown(GodownId, String),
    /// It was closed without creating anything; the reason when it could not be opened.
    Closed(Option<String>),
}

impl std::fmt::Debug for CreateOnTop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut shown = f.debug_struct("CreateOnTop");
        shown.field("made", &self.made).finish_non_exhaustive()
    }
}

impl CreateOnTop {
    /// A new ledger called `name`.
    pub(crate) fn ledger(name: &str) -> Self {
        Self::of(MasterKind::Ledger, name)
    }

    /// A new supplier with what a bill prints of it (round s112): under Sundry Creditors, with the
    /// GSTIN and its State, or as an unregistered supplier when the bill prints none.
    pub(crate) fn supplier(name: &str, gstin: Option<&str>) -> Self {
        Self {
            form: MastersScreen::one_supplier(name, gstin),
            made: None,
        }
    }

    /// A new stock item called `name`.
    pub(crate) fn item(name: &str) -> Self {
        Self::of(MasterKind::StockItem, name)
    }

    /// A new godown called `name` (round s110).
    pub(crate) fn godown(name: &str) -> Self {
        Self::of(MasterKind::Godown, name)
    }

    fn of(kind: MasterKind, name: &str) -> Self {
        Self {
            form: MastersScreen::one_for_a_voucher(kind, name),
            made: None,
        }
    }

    /// The keys of the form, for the key bar.
    pub(crate) fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        self.form.keys(tr)
    }

    /// The form's name at the left of the key bar.
    pub(crate) fn key_bar_name(&self, tr: &Tr) -> String {
        self.form.key_bar_name(tr)
    }

    /// Draws the form and says what came of it.
    pub(crate) fn show(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> OnTop {
        if self.made.is_none() {
            drop(self.form.ui(ui, ctx));
            self.made = self.form.take_created();
            if self.made.is_none() && self.form.is_done() {
                return OnTop::Closed(self.form.error_text().map(str::to_owned));
            }
        }
        let Some(made) = self.made else {
            return OnTop::Open;
        };
        if let Some(answer) = ctx.books.as_ref().and_then(|b| found(b, made)) {
            return answer;
        }
        ui.label(crate::i18n::t("voucher.saving"));
        crate::ui::skeleton::poll_repaint(ui.ctx());
        OnTop::Open
    }
}

/// The new master, once `books` hold it. A kind no voucher field takes closes the form.
fn found(books: &Books, made: CreatedId) -> Option<OnTop> {
    match made {
        CreatedId::Ledger(id) => books
            .masters
            .ledgers
            .get(&id)
            .map(|l| OnTop::Ledger(id, l.name.clone())),
        CreatedId::StockItem(id) => books
            .masters
            .stock_items
            .get(&id)
            .map(|i| OnTop::Item(id, i.name.clone())),
        CreatedId::Godown(id) => books
            .masters
            .godowns
            .get(&id)
            .map(|g| OnTop::Godown(id, g.name.clone())),
        CreatedId::Group(_)
        | CreatedId::Unit(_)
        | CreatedId::StockGroup(_)
        | CreatedId::Batch(_)
        | CreatedId::CostCategory(_)
        | CreatedId::CostCentre(_)
        | CreatedId::Currency(_) => Some(OnTop::Closed(None)),
    }
}
