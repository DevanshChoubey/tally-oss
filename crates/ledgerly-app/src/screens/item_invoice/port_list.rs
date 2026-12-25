//! The list under the port code of an export: the e-invoice system's Port Codes master
//! ([`ledgerly_model::port`]), searched by the code or by the port's name (round s111).
//!
//! The first row is the code as typed and is the one highlighted, so Enter takes what was typed,
//! as before; Down or a click picks a listed port. A code the master does not hold is still taken:
//! no page read says it is refused.

use super::export::ExportField;
use super::{Field, ItemInvoiceScreen, PICKER_LIMIT};

impl ItemInvoiceScreen {
    /// Whether the keyboard is on the port code.
    pub(super) fn on_port_code(&self) -> bool {
        self.focus == Field::Export(ExportField::PortCode)
    }

    /// The listed ports the typed text can mean; none when it is a listed code itself.
    fn port_hits(&self) -> Vec<(&'static str, &'static str)> {
        let typed = &self.draft.export.port_code;
        if ledgerly_model::port::port_name(typed).is_some() {
            return Vec::new();
        }
        ledgerly_model::port::ports_matching(typed, PICKER_LIMIT)
    }

    /// The list's rows: the code as typed, then the ports; empty when no port matches.
    pub(super) fn port_rows(&self) -> Vec<String> {
        let hits = self.port_hits();
        if hits.is_empty() {
            return Vec::new();
        }
        let typed = self.draft.export.port_code.trim().to_uppercase();
        let as_typed = self.tr.tf("invoice.port_as_typed", &[("code", &typed)]);
        std::iter::once(as_typed)
            .chain(hits.iter().map(|(code, name)| format!("{code}   {name}")))
            .collect()
    }

    /// Enter on a highlighted port: its code is written in the field.
    pub(super) fn take_listed_port(&mut self) {
        let Some(row) = self.pick_index.checked_sub(1) else {
            return;
        };
        if let Some((code, _)) = self.port_hits().get(row) {
            (*code).clone_into(&mut self.draft.export.port_code);
            self.pick_index = 0;
        }
    }
}
