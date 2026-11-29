//! Drawing the Price List screen, as the mock's `SCREENS['price-list']`
//! (`design/mock-v2/index.html`): the head with the stock group, the Price Level and the
//! Applicable From date; then one block of slab rows per item, each with a blank row to add one;
//! then the notice and a note on how the rows are read.

use egui::{Align, Align2, FontId, Layout, RichText, Ui, vec2};
use ledgerly_model::Masters;

use super::{PriceListScreen, Scope, SlabRow};
use crate::theme::{TEXT_BODY, TEXT_INPUT, TEXT_META};
use crate::ui::badge::{BadgeKind, badge};
use crate::ui::button::{ButtonKind, button_icon};
use crate::ui::icon::Icon;
use crate::ui::note::{NoteKind, note};
use crate::ui::tokens;

/// The height of an input.
const FIELD_HEIGHT: f32 = 32.0;
/// The width of each slab column.
const CELL_WIDTH: f32 = 150.0;

/// A field: `label` above `body`, `width` wide.
fn fld(ui: &mut Ui, width: f32, label: &str, body: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
        let t = tokens(ui);
        ui.label(RichText::new(label).size(TEXT_META).color(t.text_2));
        body(ui);
    });
}

/// A one-line input named `label` for screen readers.
fn input(ui: &mut Ui, label: &str, value: &mut String, width: f32, right: bool) {
    let align = if right {
        Align2::RIGHT_CENTER
    } else {
        Align2::LEFT_CENTER
    };
    let r = ui.add(
        egui::TextEdit::singleline(value)
            .font(FontId::proportional(TEXT_INPUT))
            .align(align)
            .min_size(vec2(0.0, FIELD_HEIGHT))
            .desired_width(width),
    );
    crate::ui::a11y::name(ui, &r, egui::accesskit::Role::TextInput, label);
}

impl PriceListScreen {
    /// Draws the screen; true when Save was clicked.
    pub(super) fn draw(&mut self, ui: &mut Ui, masters: Option<&Masters>) -> bool {
        let tr = self.tr.clone();
        let mut save = false;
        let saving = self.is_saving();
        crate::ui::page_head::page_head(
            ui,
            &tr.t("price_list.title"),
            Some(&tr.t("price_list.subtitle")),
            |ui| {
                ui.add_enabled_ui(!saving, |ui| {
                    if button_icon(
                        ui,
                        Some(Icon::Save),
                        &tr.t("price_list.save"),
                        Some("Ctrl+A"),
                        ButtonKind::Primary,
                    )
                    .clicked()
                    {
                        save = true;
                    }
                });
            },
        );
        egui::ScrollArea::vertical()
            .id_salt("price-list-body")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                crate::ui::card::card(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.add_enabled_ui(!saving, |ui| {
                        self.draw_head(ui, masters);
                        ui.add_space(12.0);
                        self.draw_rows(ui);
                    });
                    ui.add_space(12.0);
                    self.draw_foot(ui);
                });
            });
        save
    }

    /// The stock group, the Price Level with what it is, and Applicable From.
    fn draw_head(&mut self, ui: &mut Ui, masters: Option<&Masters>) {
        let tr = self.tr.clone();
        let levels = self.levels().to_vec();
        let new_level = self.is_new_level();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            self.draw_group(ui, masters);
            let level_label = tr.t("invoice.price.level");
            fld(ui, 440.0, &level_label, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    input(ui, &level_label, &mut self.draft.level, 240.0, false);
                    let pick = tr.t("price_list.pick_level");
                    let combo = egui::ComboBox::from_id_salt("price-list-levels")
                        .selected_text("")
                        .width(28.0)
                        .show_ui(ui, |ui| {
                            for level in &levels {
                                if ui
                                    .selectable_label(self.draft.level.trim() == level, level)
                                    .clicked()
                                {
                                    level.clone_into(&mut self.draft.level);
                                }
                            }
                        });
                    crate::ui::a11y::name(
                        ui,
                        &combo.response,
                        egui::accesskit::Role::ComboBox,
                        &pick,
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let t = tokens(ui);
                    if new_level {
                        badge(ui, BadgeKind::Warn, &tr.t("price_list.new_level"));
                        ui.label(
                            RichText::new(tr.t("price_list.new_level_hint"))
                                .size(TEXT_META)
                                .color(t.text_3),
                        );
                    } else if !levels.is_empty() {
                        ui.label(
                            RichText::new(
                                tr.tf("price_list.level_hint", &[("levels", &levels.join(", "))]),
                            )
                            .size(TEXT_META)
                            .color(t.text_3),
                        );
                    }
                });
            });
            let from_label = tr.t("masters.field.applicable_from");
            fld(ui, 160.0, &from_label, |ui| {
                input(ui, &from_label, &mut self.draft.from_text, 150.0, false);
            });
        });
    }

    /// The Stock group list: All items, then the company's groups by name.
    fn draw_group(&mut self, ui: &mut Ui, masters: Option<&Masters>) {
        let tr = self.tr.clone();
        let all = tr.t("price_list.all_items");
        let mut groups: Vec<(ledgerly_core::StockGroupId, String)> = masters.map_or_default(|m| {
            m.stock_groups
                .values()
                .map(|g| (g.id, g.name.clone()))
                .collect()
        });
        groups.sort_by_cached_key(|(id, name)| (name.to_lowercase(), *id));
        let shown = match self.draft.scope {
            Scope::AllItems => all.clone(),
            Scope::Group(g) => groups
                .iter()
                .find(|(id, _)| *id == g)
                .map_or_else(String::new, |(_, name)| name.clone()),
        };
        let group_label = tr.t("price_list.group");
        fld(ui, 220.0, &group_label, |ui| {
            let combo = egui::ComboBox::from_id_salt("price-list-group")
                .selected_text(shown)
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.draft.scope, Scope::AllItems, &all);
                    for (id, name) in &groups {
                        ui.selectable_value(&mut self.draft.scope, Scope::Group(*id), name);
                    }
                });
            crate::ui::a11y::name(
                ui,
                &combo.response,
                egui::accesskit::Role::ComboBox,
                &group_label,
            );
        });
    }

    /// The heading row, then each item's block: its name and unit, its rows and a blank row.
    fn draw_rows(&mut self, ui: &mut Ui) {
        let tr = self.tr.clone();
        let heads = [
            tr.t("price_list.col.from"),
            tr.t("price_list.col.less_than"),
            tr.t("price_list.col.rate"),
            tr.t("price_list.col.discount"),
        ];
        if self.draft.blocks.is_empty() {
            let t = tokens(ui);
            ui.label(
                RichText::new(tr.t("price_list.no_items"))
                    .size(TEXT_BODY)
                    .color(t.text_2),
            );
            return;
        }
        let t = tokens(ui);
        ui.spacing_mut().item_spacing = vec2(12.0, 6.0);
        ui.horizontal(|ui| {
            for head in &heads {
                ui.allocate_ui_with_layout(
                    vec2(CELL_WIDTH, 18.0),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        ui.label(RichText::new(head).size(TEXT_META).strong().color(t.text_3));
                    },
                );
            }
        });
        for block in &mut self.draft.blocks {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(
                    RichText::new(&block.name)
                        .size(TEXT_BODY)
                        .strong()
                        .color(t.text),
                );
                ui.label(
                    RichText::new(tr.tf("price_list.rate_per", &[("unit", &block.unit)]))
                        .size(TEXT_META)
                        .color(t.text_3),
                );
            });
            let mut spare = SlabRow::default();
            let rows = block.rows.iter_mut().chain(std::iter::once(&mut spare));
            for (n, row) in rows.enumerate() {
                ui.horizontal(|ui| {
                    let cells = [
                        (&mut row.from, &heads[0]),
                        (&mut row.less_than, &heads[1]),
                        (&mut row.rate, &heads[2]),
                        (&mut row.discount, &heads[3]),
                    ];
                    for (value, head) in cells {
                        // A screen reader hears which item and row the cell is in.
                        let name = tr.tf(
                            "price_list.cell",
                            &[
                                ("column", head),
                                ("item", &block.name),
                                ("row", &(n + 1).to_string()),
                            ],
                        );
                        input(ui, &name, value, CELL_WIDTH, true);
                    }
                });
            }
            if spare != SlabRow::default() {
                block.rows.push(spare);
            }
        }
    }

    /// The notice, then how the rows are read.
    fn draw_foot(&self, ui: &mut Ui) {
        let tr = &self.tr;
        if let Some(text) = self.notice_text() {
            let kind = if self.notice_is_error() {
                NoteKind::Bad
            } else {
                NoteKind::Ok
            };
            note(ui, kind, text);
            ui.add_space(6.0);
        }
        let t = tokens(ui);
        let level = self.draft.level.trim();
        let lead = match self.applicable_from() {
            _ if self.is_new_level() => format!("{} ", tr.t("price_list.foot_new")),
            Some(from) if !level.is_empty() => format!(
                "{} ",
                tr.tf(
                    "price_list.foot_prefill",
                    &[("level", level), ("date", &crate::ui::format::date(from))],
                )
            ),
            Some(_) | None => String::new(),
        };
        ui.label(
            RichText::new(format!("{lead}{}", tr.t("price_list.foot")))
                .size(TEXT_META)
                .color(t.text_3),
        );
    }
}
