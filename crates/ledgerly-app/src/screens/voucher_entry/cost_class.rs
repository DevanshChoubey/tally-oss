//! The cost centre classes in a line's cost centres (round s111): a button for each class, and a
//! class name typed where a centre goes. Either fills in the parts the class gives; Enter on the
//! empty centre after them accepts, as for parts typed by hand. The engine works out the parts
//! ([`ledgerly_api::split_by_cost_class`]) and refuses a class whose split is not whole paise.

use egui::Ui;
use ledgerly_api::{CostClass, split_by_cost_class};
use ledgerly_core::Outcome;
use ledgerly_model::Masters;

use super::cost::CostDraft;
use super::state::{Field, VoucherEntryScreen};
use crate::i18n::t;
use crate::screens::wire::{Done, Latest};
use crate::theme::TEXT_CAP;
use crate::ui::button::{ButtonKind, button};
use crate::ui::{para_text, tokens};
use crate::worker::ApiWorker;

/// The classes of the company, read when a line's cost centres first open and after each change
/// of the books.
#[derive(Debug, Default)]
pub(super) struct CostClasses {
    list: Vec<CostClass>,
    call: Latest<Vec<CostClass>>,
    asked: bool,
}

impl CostClasses {
    /// Reads the classes when they are wanted and not known. Whether a read is running.
    pub(super) fn drive(&mut self, worker: &ApiWorker, wanted: bool) -> bool {
        if wanted && (!self.asked || self.call.is_stale()) {
            self.asked = true;
            // A list that cannot be read offers no class: the parts are then typed.
            self.call
                .start(worker, |api| api.cost_classes().unwrap_or_default());
        }
        if let Some(Done::Ready(list)) = self.call.poll() {
            self.list = list;
        }
        self.call.is_pending()
    }
}

impl VoucherEntryScreen {
    /// The classes the open line can be split by.
    #[must_use]
    pub fn cost_classes(&self) -> &[CostClass] {
        &self.cost_classes.list
    }

    /// The class named `name` (case does not matter).
    pub(super) fn cost_class_named(&self, name: &str) -> Option<CostClass> {
        let name = name.trim().to_lowercase();
        let mut classes = self.cost_classes.list.iter();
        classes.find(|c| c.name.to_lowercase() == name).cloned()
    }

    /// Fills the open line's cost centres with the parts `class` gives, in place of any typed.
    pub fn split_line_by(&mut self, masters: &Masters, class: &CostClass) {
        let Some(row) = self.cost_panel else {
            return;
        };
        let Some(amount) = self.draft.line_amount(row).ok().flatten() else {
            return;
        };
        let parts = match split_by_cost_class(masters, class, amount) {
            Outcome::Value(parts) => parts,
            Outcome::Unsupported(u) => return self.fail(u.reason),
        };
        let name = |id| masters.cost_centres.get(id).map(|c| c.name.clone());
        let mut cost: Vec<CostDraft> = parts
            .iter()
            .map(|p| CostDraft {
                category: Some(p.category),
                centre_text: name(&p.centre).unwrap_or_default(),
                amount_text: p.amount.to_rupees().to_string(),
            })
            .collect();
        let next = cost.len();
        cost.push(CostDraft::default());
        if let Some(r) = self.draft.rows.get_mut(row) {
            r.cost = cost;
            r.cost_done = false;
        }
        self.go(Field::CostCentre(next));
    }

    /// The buttons over the parts, one for each class; nothing while the company has none.
    pub(super) fn draw_cost_classes(&mut self, ui: &mut Ui, masters: &Masters) {
        if self.cost_classes.list.is_empty() {
            return;
        }
        let mut chosen = None;
        ui.label(para_text(
            &t("cost_class.split_by"),
            TEXT_CAP,
            tokens(ui).text_2,
        ));
        ui.horizontal_wrapped(|ui| {
            for class in &self.cost_classes.list {
                if button(ui, &class.name, None, ButtonKind::Secondary).clicked() {
                    chosen = Some(class.clone());
                }
            }
        });
        ui.add_space(8.0);
        if let Some(class) = chosen {
            self.split_line_by(masters, &class);
        }
    }
}
