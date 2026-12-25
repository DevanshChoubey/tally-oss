//! F4 in the day book: one voucher type, or all of them.
//!
//! The product's Day Book lists one type after "F4 (Voucher Type)", and shows that type's total
//! (<https://help.tallysolutions.com/day-book-tally/>, read 2026-12-05). The type is a filter the
//! engine applies ([`ledgerly_api::ReportFilter::voucher_types`]); nothing is left out here.

use egui::{Key, Modifiers, Ui};
use ledgerly_core::VoucherTypeId;
use ledgerly_model::Books;

use super::{KeyCmd, ReportViewScreen, pending_report, read_keys};
use crate::i18n;
use crate::ui::pick::{PickOption, pick};

/// Width of the list's field.
const FIELD_WIDTH: f32 = 260.0;

/// The voucher type the day book lists, and the open list of types.
#[derive(Debug, Default)]
pub(super) struct TypeFilter {
    /// F4 was pressed; the list opens once the company's types are at hand.
    pub(super) wanted: bool,
    /// The lines of the open list: all types, then each type by name.
    list: Option<Vec<PickOption<Option<VoucherTypeId>>>>,
    focus_pending: bool,
    /// The type listed, or `None` for all of them.
    chosen: Option<(VoucherTypeId, String)>,
}

impl TypeFilter {
    /// Whether the list is open, so the report's own keys wait.
    pub(super) fn is_open(&self) -> bool {
        self.list.is_some()
    }

    /// The name of the one type listed.
    pub(super) fn name(&self) -> Option<&str> {
        self.chosen.as_ref().map(|(_, name)| name.as_str())
    }

    /// Opens the list if F4 asked for it.
    pub(super) fn open(&mut self, books: Option<&Books>) {
        if !std::mem::take(&mut self.wanted) {
            return;
        }
        let Some(books) = books else {
            return;
        };
        let mut types: Vec<_> = books
            .masters
            .voucher_types
            .values()
            .map(|t| PickOption::new(Some(t.id), t.name.clone()))
            .collect();
        types.sort_by(|a, b| a.name.cmp(&b.name));
        types.insert(0, PickOption::new(None, i18n::t("daybook.all_types")));
        self.list = Some(types);
        self.focus_pending = true;
    }

    /// Draws the open list. Returns whether a line was chosen in this frame.
    fn draw(&mut self, ui: &mut Ui) -> bool {
        let Some(list) = self.list.as_ref() else {
            return false;
        };
        let form = ui.scope_id().with("day-book-type");
        let id = form.with("type");
        let mut current = Some(self.chosen.as_ref().map(|(id, _)| *id));
        let label = i18n::lit("Voucher type");
        let mut chosen = false;
        // Before the field is drawn, so it sees the keyboard arrive and lists its types.
        if std::mem::take(&mut self.focus_pending) {
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
        ui.horizontal(|ui| {
            ui.label(label.as_str());
            chosen = pick(ui, form, id, &label, FIELD_WIDTH, &mut current, list, "").chosen;
        });
        if !chosen {
            return false;
        }
        self.chosen = current.flatten().and_then(|id| {
            let option = list.iter().find(|o| o.value == Some(id))?;
            Some((id, option.name.clone()))
        });
        self.list = None;
        true
    }
}

impl ReportViewScreen {
    /// The voucher type F4 chose, or `None` while the day book lists every type.
    #[must_use]
    pub fn voucher_type_shown(&self) -> Option<&str> {
        self.types.name()
    }

    /// The keys of this frame. While the list of types is open they are the list's, and Esc
    /// closes it and leaves the report as it was.
    pub(super) fn take_keys(&mut self, ctx: &egui::Context) -> Vec<KeyCmd> {
        if !self.types.is_open()
            && !self.auto_column.is_open()
            && !self.configure.is_open()
            && !self.choices.is_open()
        {
            return read_keys(
                ctx,
                self.period_edit.is_some(),
                self.look(),
                self.has_auto_column(),
                super::LedgerKeys {
                    monthly: self.ledger_of_vouchers().is_some(),
                    daily: self.has_daily(),
                    configure: self.config_option().is_some(),
                },
            );
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.types.list = None;
            self.auto_column.close();
            self.configure.close();
            self.choices.close();
        }
        Vec::new()
    }

    /// Draws the open list of voucher types, and asks the engine for the day book of the one
    /// chosen.
    pub(super) fn draw_type_list(&mut self, ui: &mut Ui) {
        if !self.types.draw(ui) {
            return;
        }
        let Some(run) = self.worker.as_mut() else {
            return;
        };
        run.engine.filter.voucher_types = self.types.chosen.iter().map(|(id, _)| *id).collect();
        let params = self.report.params;
        // The figures of another type are not left on screen while the engine answers.
        self.report = pending_report(params);
        self.lines = None;
        self.read.take();
        self.selected = 0;
        self.refresh(params);
    }
}
