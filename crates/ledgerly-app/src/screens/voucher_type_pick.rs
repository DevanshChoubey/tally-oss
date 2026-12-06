//! The list of voucher types a new voucher is entered in (round s37).
//!
//! "Alt+G (Go To) > Create Voucher > F8 (Sales) > select the POS voucher type"
//! (`help.tallysolutions.com/point-of-sale-tally/`) and "Create Voucher > press F10 (Other
//! Vouchers) > type or select the Stock Journal voucher class"
//! (`help.tallysolutions.com/inventory-entry-tally/`), both read 2026-12-06. Neither page says when
//! the list appears, what F10 lists or in what order, so these are ours: a kind's key shows this
//! list only when the company has more than one active type of that kind
//! ([`crate::shell::navigate::kind_screen`]); F10 lists every active type that has an entry
//! screen; rows are in the order the types were created (by id). Typed text narrows the list to
//! the types whose name holds it; Enter opens a new voucher of the type on the cursor in the
//! list's place, so Esc there does not come back here. Mock states `voucher-type-pick.sales` and
//! `voucher-type-pick.other`.

use egui::{Event, Key, Modifiers, Ui};
use ledgerly_core::VoucherTypeId;
use ledgerly_model::{BaseVoucherKind, Books};

use crate::i18n::{Tr, t, tf};
use crate::screen::{AppCtx, KeyHint, Screen, ScreenAction};
use crate::ui::card::card_flush;
use crate::ui::mock_table::{self, Width};
use crate::ui::note::NoteKind;
use crate::ui::page_head::page_head;

/// The list's columns: the voucher type and the type of voucher it is.
const COLUMNS: [Width; 2] = [Width::Rest, Width::Rest];

/// What the list was opened for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickFor {
    /// A kind's key (F8 Sales, F5 Payment, ...) with more than one active type of that kind.
    Kind(BaseVoucherKind),
    /// F10, Other Vouchers: every active type that has an entry screen.
    Other,
}

/// One row: a voucher type and the name of the type of voucher it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickRow {
    /// The voucher type.
    pub id: VoucherTypeId,
    /// Its name.
    pub name: String,
    /// The name of its type of voucher (the seed type's name for its base kind).
    pub base_name: String,
}

/// The list of voucher types to enter a new voucher in.
#[derive(Debug)]
pub struct VoucherTypePickScreen {
    pick: PickFor,
    rows: Vec<PickRow>,
    find: String,
    selected: usize,
    notice: Option<String>,
}

/// Whether a voucher of `kind` has an entry screen: Memorandum and Reversing Journal have none,
/// so F10 leaves them out rather than list a type that cannot open.
#[must_use]
pub const fn has_entry_screen(kind: BaseVoucherKind) -> bool {
    match kind {
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => true,
        BaseVoucherKind::Memorandum | BaseVoucherKind::ReversingJournal => false,
    }
}

/// The seed name of `kind`'s type of voucher, as Masters shows it.
fn base_name(kind: BaseVoucherKind) -> String {
    ledgerly_model::seed_voucher_types::default_voucher_types()
        .into_iter()
        .find(|seed| seed.base == kind)
        .map_or_default(|seed| seed.name)
}

impl VoucherTypePickScreen {
    /// The list for `pick` over the active types of `books`, in the order they were created.
    #[must_use]
    pub fn new(books: &Books, pick: PickFor) -> Self {
        let rows = books
            .masters
            .voucher_types
            .values()
            .filter(|vt| {
                // A type the signed-in level may not create is left out (round s38).
                vt.active
                    && !crate::permits::type_hidden(vt.id)
                    && match pick {
                        PickFor::Kind(kind) => vt.base == kind,
                        PickFor::Other => has_entry_screen(vt.base),
                    }
            })
            .map(|vt| PickRow {
                id: vt.id,
                name: vt.name.clone(),
                base_name: base_name(vt.base),
            })
            .collect();
        Self {
            pick,
            rows,
            find: String::new(),
            selected: 0,
            notice: None,
        }
    }

    /// The rows the typed text leaves, in order.
    #[must_use]
    pub fn shown(&self) -> Vec<&PickRow> {
        let find = self.find.to_lowercase();
        self.rows
            .iter()
            .filter(|r| find.is_empty() || r.name.to_lowercase().contains(&find))
            .collect()
    }

    /// Reads this frame's keys and typed text; `true` when Enter asked for the voucher.
    fn handle_keys(&mut self, ui: &mut Ui) -> bool {
        // A field that has the keyboard (the palette, the top bar's search) keeps its own text
        // and keys; the list's own field never takes it.
        if ui.ctx().text_edit_focused() {
            return false;
        }
        let (open, down, up, back, typed) = ui.input_mut(|i| {
            let mut typed = String::new();
            i.events.retain(|e| {
                if let Event::Text(s) = e {
                    typed.push_str(s);
                    false
                } else {
                    true
                }
            });
            (
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::Backspace),
                typed,
            )
        });
        if back {
            let _last = self.find.pop();
            self.selected = 0;
        }
        if !typed.is_empty() {
            self.find.push_str(&typed);
            self.selected = 0;
        }
        let count = self.shown().len();
        if down && count > 0 {
            self.selected = (self.selected + 1).min(count - 1);
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        }
        self.selected = self.selected.min(count.saturating_sub(1));
        open
    }

    /// A new voucher of the type on the cursor, or why it cannot open.
    fn open(&self, ctx: &AppCtx) -> Result<Box<dyn Screen>, String> {
        let row = self
            .shown()
            .get(self.selected)
            .map(|r| r.id)
            .ok_or_else(|| t("vtpick.none_left"))?;
        let books = ctx.books.as_ref().ok_or_else(|| t("vtpick.no_company"))?;
        crate::shell::navigate::type_screen(books, row, crate::shell::navigate::today())
            .map_err(|e| e.to_string())
    }

    /// The list; `Some(row)` when a row was double-clicked.
    fn draw_list(&self, ui: &mut Ui) -> Option<usize> {
        let shown = self.shown();
        if shown.is_empty() {
            let _shown = crate::ui::note::note(
                ui,
                NoteKind::Warn,
                &tf("vtpick.no_match", &[("text", &self.find)]),
            );
            return None;
        }
        let mut clicked = None;
        card_flush(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let head = [t("vtpick.col.type"), t("vtpick.col.base")];
            let head: Vec<&str> = head.iter().map(String::as_str).collect();
            let cells = shown
                .iter()
                .map(|r| {
                    vec![
                        mock_table::text_owned(r.name.clone()),
                        mock_table::text_owned(r.base_name.clone()),
                    ]
                })
                .collect();
            let (_, lines) =
                mock_table::table_rows(ui, &COLUMNS, Some(&head), cells, Some(self.selected));
            for (at, (line, r)) in lines.iter().zip(&shown).enumerate() {
                let response = ui.interact(
                    *line,
                    ui.make_persistent_id(("voucher-type-pick-row", at)),
                    egui::Sense::click(),
                );
                crate::ui::a11y::name(ui, &response, egui::Role::Row, &r.name);
                if response.double_clicked() {
                    clicked = Some(at);
                }
            }
        });
        clicked
    }
}

impl Screen for VoucherTypePickScreen {
    fn title(&self, tr: &Tr) -> String {
        match self.pick {
            PickFor::Kind(_) => tr.t("vtpick.title_kind"),
            PickFor::Other => tr.t("vtpick.title_other"),
        }
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(match self.pick {
            PickFor::Kind(kind) => tr.tf(
                "vtpick.sub_kind",
                &[
                    ("kind", &base_name(kind)),
                    ("count", &self.rows.len().to_string()),
                ],
            ),
            PickFor::Other => tr.t("vtpick.sub_other"),
        })
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        vec![
            KeyHint::new(tr.t("vtpick.kb.type_key"), tr.t("vtpick.kb.type")),
            KeyHint::new("\u{2191} / \u{2193}", tr.t("vtpick.kb.move")),
            KeyHint::new("Enter", tr.t("vtpick.kb.open")),
            KeyHint::new("Esc", tr.t("vtpick.kb.back")),
        ]
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        self.shown().get(self.selected).map(|r| r.name.clone())
    }

    fn enters_vouchers(&self) -> bool {
        true
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        let mut open = self.handle_keys(ui);
        let title = self.title(&ctx.tr);
        let sub = self.subtitle(&ctx.tr);
        page_head(ui, &title, sub.as_deref(), |_| {});
        // The typed text is read above, so the field only shows it (mock: `#vtp-find`); it never
        // takes the keyboard, so Esc, F10 and the kind keys keep their meaning here.
        let label = t("vtpick.find");
        ui.label(egui::RichText::new(&label).strong());
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.find)
                .hint_text(t("vtpick.find_hint"))
                .min_size(egui::vec2(0.0, 32.0))
                .align(egui::Align2::LEFT_CENTER)
                .desired_width(420.0)
                .interactive(false),
        );
        crate::ui::a11y::name(ui, &field, egui::Role::TextInput, &label);
        ui.add_space(10.0);
        if let Some(note) = &self.notice {
            let _shown = crate::ui::note::note(ui, NoteKind::Bad, note);
        }
        if let Some(at) = self.draw_list(ui) {
            self.selected = at;
            open = true;
        }
        if open {
            match self.open(ctx) {
                Ok(screen) => return ScreenAction::Replace(screen),
                Err(why) => self.notice = Some(why),
            }
        }
        ScreenAction::Stay
    }
}
