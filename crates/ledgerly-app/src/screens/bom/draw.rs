//! Drawing the Bill of materials screen to the mock's `SCREENS.bom`: the page head, then one sheet
//! with the stock item, the Name of BOM and the Unit of manufacture, the lines, and the foot with
//! the notice.

use egui::{Id, Key, Ui};
use ledgerly_model::Masters;

use super::{BomField, BomNotice, BomScreen};
use crate::screens::voucher_sheet::{self as sheet, Col, InputSpec, Look};
use crate::theme::TEXT_BODY;
use crate::ui::button::{ButtonKind, button_icon};
use crate::ui::icon::Icon;
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::{para_text, tokens};

const COLS: [Col; 6] = [
    Col::text("#", 36.0),
    Col::rest("Item"),
    Col::text("Godown", 170.0),
    Col::text("Type of Item", 140.0),
    Col::num("Quantity", 130.0),
    Col::num("Rate (%)", 110.0),
];

/// What the boxes reported this frame, applied after drawing.
enum Event {
    Focus(BomField),
    Typed(BomField),
    Submit(BomField),
}

struct Cx<'a> {
    want: Option<BomField>,
    events: &'a mut Vec<Event>,
}

fn field(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    (id, at): (Id, BomField),
    text: &mut String,
    (name, hint): (&str, &str),
    (look, numeric): (Look, bool),
) {
    let response = sheet::input(
        ui,
        text,
        &InputSpec {
            id,
            hint,
            look,
            numeric,
            invalid: false,
            bad_ink: false,
            width: None,
        },
    );
    crate::ui::a11y::name(ui, &response, egui::accesskit::Role::TextInput, name);
    if cx.want == Some(at) {
        response.request_focus();
    }
    if response.has_focus() {
        cx.events.push(Event::Focus(at));
    }
    if response.lost_focus() && ui.ctx().input(|i| i.key_pressed(Key::Enter)) {
        cx.events.push(Event::Submit(at));
    }
    if response.changed() {
        cx.events.push(Event::Typed(at));
    }
}

impl BomScreen {
    /// Draws the screen. Returns `true` when Save was clicked.
    pub(super) fn draw(&mut self, ui: &mut Ui, masters: &Masters, with_boms: &[String]) -> bool {
        let tr = crate::i18n::current();
        let base = ui.scope_id().with("bom");
        let busy = self.save.is_pending();
        let mut events = Vec::new();
        let mut save = false;
        let want = self.focus_pending.then_some(self.focus);
        self.focus_pending = false;
        let title = crate::Screen::title(self, &tr);
        let subtitle = crate::Screen::subtitle(self, &tr);
        ui.add_enabled_ui(!busy, |ui| {
            page_head(ui, &title, subtitle.as_deref(), |ui| {
                save = button_icon(
                    ui,
                    Some(Icon::Save),
                    &tr.lit("Save"),
                    Some("Ctrl+A"),
                    ButtonKind::Primary,
                )
                .clicked();
            });
            let mut cx = Cx {
                want,
                events: &mut events,
            };
            sheet::scroll(ui, sheet::ITEMS_MIN_WIDTH, |ui| {
                sheet::sheet(ui, |ui| {
                    self.draw_head(ui, base, masters, with_boms, &mut cx);
                    self.draw_lines(ui, base, masters, &mut cx);
                    self.draw_foot(ui, masters);
                })
            });
        });
        let had = !events.is_empty();
        self.keyboard_on = events.iter().find_map(|e| match e {
            Event::Focus(at) => Some(*at),
            Event::Typed(_) | Event::Submit(_) => None,
        });
        for e in events {
            match e {
                Event::Focus(at) => self.focus = at,
                Event::Typed(at) => self.typed(at),
                Event::Submit(at) => self.submit(masters, at),
            }
        }
        if had {
            ui.ctx().request_repaint();
        }
        save
    }

    fn draw_head(
        &mut self,
        ui: &mut Ui,
        base: Id,
        masters: &Masters,
        with_boms: &[String],
        cx: &mut Cx<'_>,
    ) {
        let unit = self
            .draft
            .item
            .and_then(|id| masters.stock_items.get(&id))
            .and_then(|i| masters.units.get(&i.unit))
            .map(|u| u.symbol.clone());
        sheet::head(ui, |ui, total| {
            sheet::head_row(ui, |ui| {
                sheet::fld(
                    ui,
                    total,
                    2,
                    |ui| sheet::caption(ui, &crate::i18n::lit("Stock item"), None),
                    |ui| {
                        field(
                            ui,
                            cx,
                            (base.with("item"), BomField::Item),
                            &mut self.draft.item_text,
                            ("Stock item", "Type to search"),
                            (Look::Boxed, false),
                        );
                        if self.draft.item.is_none() && !with_boms.is_empty() {
                            sheet::hint(ui, &format!("Items with a BOM: {}", with_boms.join(", ")));
                        }
                    },
                );
                sheet::fld(
                    ui,
                    total,
                    1,
                    |ui| sheet::caption(ui, &crate::i18n::lit("Name of BOM"), None),
                    |ui| {
                        field(
                            ui,
                            cx,
                            (base.with("name"), BomField::Name),
                            &mut self.draft.name,
                            ("Name of BOM", ""),
                            (Look::Boxed, false),
                        );
                    },
                );
                sheet::fld(
                    ui,
                    total,
                    1,
                    |ui| sheet::caption(ui, &crate::i18n::lit("Unit of manufacture"), None),
                    |ui| {
                        field(
                            ui,
                            cx,
                            (base.with("unit"), BomField::Unit),
                            &mut self.draft.unit_text,
                            ("Unit of manufacture", ""),
                            (Look::Boxed, true),
                        );
                        if let Some(u) = &unit {
                            sheet::hint(ui, u);
                        }
                    },
                );
            });
        });
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one block per column of the lines table"
    )]
    fn draw_lines(&mut self, ui: &mut Ui, base: Id, masters: &Masters, cx: &mut Cx<'_>) {
        let units: Vec<String> = self
            .draft
            .rows
            .iter()
            .map(|r| {
                r.item
                    .and_then(|id| masters.stock_items.get(&id))
                    .and_then(|it| masters.units.get(&it.unit))
                    .map_or_else(String::new, |u| u.symbol.clone())
            })
            .collect();
        let focused = match self.focus {
            BomField::LineItem(i)
            | BomField::LineGodown(i)
            | BomField::LineKind(i)
            | BomField::LineQty(i)
            | BomField::LineRate(i) => Some(i),
            BomField::Item | BomField::Name | BomField::Unit => None,
        };
        let rows = &mut self.draft.rows;
        let count = rows.len();
        ui.add_space(8.0);
        sheet::lines(
            ui,
            &COLS,
            count,
            |r| focused == Some(r),
            |ui, r, c| {
                let Some(row) = rows.get_mut(r) else {
                    return;
                };
                let n = r.saturating_add(1);
                let id = |what: &str| base.with((what, r));
                let cell = (Look::Cell, false);
                match c {
                    0 => {
                        let t = tokens(ui);
                        ui.label(para_text(&n.to_string(), TEXT_BODY, t.text_2));
                    }
                    1 => {
                        let hint = if row.is_blank() {
                            "Next item, or Enter on empty to end the list"
                        } else {
                            ""
                        };
                        field(
                            ui,
                            cx,
                            (id("item"), BomField::LineItem(r)),
                            &mut row.item_text,
                            (&format!("Item, row {n}"), hint),
                            cell,
                        );
                    }
                    2 => field(
                        ui,
                        cx,
                        (id("godown"), BomField::LineGodown(r)),
                        &mut row.godown_text,
                        (&format!("Godown, row {n}"), ""),
                        cell,
                    ),
                    3 => field(
                        ui,
                        cx,
                        (id("kind"), BomField::LineKind(r)),
                        &mut row.kind_text,
                        (&format!("Type of Item, row {n}"), ""),
                        cell,
                    ),
                    4 => {
                        if let Some(u) = units.get(r).filter(|u| !u.is_empty()) {
                            let t = tokens(ui);
                            ui.label(para_text(u, TEXT_BODY, t.text_3));
                        }
                        field(
                            ui,
                            cx,
                            (id("qty"), BomField::LineQty(r)),
                            &mut row.qty_text,
                            (&format!("Quantity, row {n}"), ""),
                            (Look::Cell, true),
                        );
                    }
                    _rate => field(
                        ui,
                        cx,
                        (id("rate"), BomField::LineRate(r)),
                        &mut row.rate_text,
                        (&format!("Rate (%), row {n}"), ""),
                        (Look::Cell, true),
                    ),
                }
            },
        );
    }

    fn draw_foot(&self, ui: &mut Ui, masters: &Masters) {
        let item = self.draft.item.and_then(|id| masters.stock_items.get(&id));
        let unit = item
            .and_then(|i| masters.units.get(&i.unit))
            .map_or("", |u| u.symbol.as_str());
        let what = item.map_or_else(
            || "the item".to_owned(),
            |i| format!("{} {unit} of {}", self.draft.unit_text.trim(), i.name),
        );
        let notice = self.notice.clone();
        sheet::foot(ui, |left, _right| {
            match &notice {
                Some(BomNotice::Failed(text)) => {
                    note(left, NoteKind::Bad, text);
                }
                Some(BomNotice::Saved(text)) => {
                    note(left, NoteKind::Info, text);
                }
                None => {}
            }
            sheet::hint(
                left,
                &format!(
                    "The quantities are for {what}. A co-product, by-product or scrap line takes \
                     its Rate (%) of the cost; the item takes the rest. Saving puts the BOM on the \
                     item."
                ),
            );
        });
    }
}
