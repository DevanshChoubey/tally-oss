//! The side card of the ledger drill (`design/mock-v2/index.html` `balance-sheet.ledger`, lines
//! 1618-1622): the ledger's name, its group, GSTIN and credit days from the masters, the open
//! bills the engine's outstanding report lists, and the "Alter ledger" button.
//!
//! Nothing is worked out here. The group, GSTIN and credit days are fields of the ledger master
//! copied as stored; the open bills are the engine's ([`PartyBills`]), asked on the worker; a
//! field the master does not hold shows "None" and a bill list the engine could not give shows
//! why.

use egui::{Align, Id, Layout, RichText, Ui, vec2};
use ledgerly_api::PartySide;
use ledgerly_core::{LedgerId, Period};
use ledgerly_model::Books;

use crate::screens::masters::bills::PartyBills;
use crate::screens::masters::open_bills_body;
use crate::theme::{SPACE_2, TEXT_BODY, TEXT_H2, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::card;
use crate::ui::table::{self, CellPlace, RowState, T_ROW_HEIGHT};
use crate::ui::{bold_font, tokens};
use crate::worker::ApiWorker;

/// What the card says for a field the master does not hold.
const NONE: &str = "None";

/// The master fields the card shows, as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SideInfo {
    /// The ledger.
    pub ledger: LedgerId,
    /// The ledger's name.
    pub name: String,
    /// The name of its group.
    pub group: String,
    /// Its GSTIN, when the master holds one.
    pub gstin: Option<String>,
    /// Its default credit days, when the master holds them.
    pub credit_days: Option<u32>,
    /// Whether it is a customer or a supplier, which can get a letter (round s110).
    pub party: bool,
}

/// The card's fields for `ledger`, or `None` when the books do not hold it or its group.
pub(super) fn side_info(books: &Books, ledger: LedgerId) -> Option<SideInfo> {
    let l = books.masters.ledgers.get(&ledger)?;
    let group = crate::screens::masters::ledger_group_name(&books.masters, l)?;
    Some(SideInfo {
        ledger,
        name: l.name.clone(),
        group,
        gstin: l
            .party_latest()
            .and_then(|p| p.gstin.as_ref().map(|g| g.as_str().to_owned())),
        credit_days: l.bill_wise.as_ref().and_then(|b| b.default_credit_days),
        party: PartySide::of(books, ledger).is_some(),
    })
}

/// The button of the card that was clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SideClick {
    /// Alter ledger.
    Alter,
    /// Statement or letter (round s110).
    Letters,
}

/// The card's state: the open bills and which ledger and period they were asked for.
#[derive(Debug, Default)]
pub(super) struct LedgerSide {
    info: Option<SideInfo>,
    bills: PartyBills,
    asked: Option<(LedgerId, Period)>,
}

impl LedgerSide {
    /// Sets the card for `info` (or none) and asks for the bills when the ledger or period moved.
    pub(super) fn follow(&mut self, info: Option<SideInfo>, period: Period) {
        match &info {
            Some(i) => {
                if self.asked != Some((i.ledger, period)) {
                    self.bills.request(i.ledger, period);
                    self.asked = Some((i.ledger, period));
                }
            }
            None => self.asked = None,
        }
        self.info = info;
    }

    /// Takes a finished answer and sends a waiting request.
    pub(super) fn tick(&mut self, worker: Option<&ApiWorker>) {
        if self.bills.is_stale()
            && let Some((ledger, period)) = self.asked
        {
            self.bills.request(ledger, period);
        }
        self.bills.tick(worker);
    }

    /// The ledger the card is for.
    pub(super) fn ledger(&self) -> Option<LedgerId> {
        self.info.as_ref().map(|i| i.ledger)
    }

    /// The ledger the card is for, when it is a customer or a supplier.
    pub(super) fn party(&self) -> Option<LedgerId> {
        self.info.as_ref().filter(|i| i.party).map(|i| i.ledger)
    }

    /// Draws the card; gives the button clicked.
    pub(super) fn draw(&self, ui: &mut Ui) -> Option<SideClick> {
        let info = self.info.as_ref()?;
        let mut click = None;
        card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let t = tokens(ui);
            let h2 = bold_font(ui, TEXT_H2);
            ui.label(RichText::new(&info.name).font(h2).color(t.text));
            ui.add_space(SPACE_2);
            let days = info.credit_days.map(|d| d.to_string());
            prop_row(ui, &crate::i18n::t("masters.col.group"), &info.group);
            prop_row(ui, "GSTIN", info.gstin.as_deref().unwrap_or(NONE));
            let credit = crate::i18n::t("masters.field.credit_days");
            prop_row(ui, &credit, days.as_deref().unwrap_or(NONE));
            ui.add_space(SPACE_2 * 2.0);
            let h3 = bold_font(ui, TEXT_BODY);
            ui.label(
                RichText::new(crate::i18n::t("masters.bills.heading"))
                    .font(h3)
                    .color(t.text),
            );
            ui.add_space(SPACE_2);
            open_bills_body(ui, &self.bills);
            ui.add_space(SPACE_2 * 2.0);
            ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                if button(
                    ui,
                    &crate::i18n::t("s110.ledger.alter"),
                    Some("Ctrl+Enter"),
                    ButtonKind::Secondary,
                )
                .clicked()
                {
                    click = Some(SideClick::Alter);
                }
            });
            if info.party {
                ui.add_space(SPACE_2);
                let label = crate::i18n::t("s110.docs.open");
                if button(ui, &label, Some("Alt+L"), ButtonKind::Secondary).clicked() {
                    click = Some(SideClick::Letters);
                }
            }
        });
        click
    }
}

/// The height kept under a ledger's table for [`hint_below`], so the table stays put when the hint
/// comes and goes.
pub(super) const HINT_HEIGHT: f32 = 28.0;

/// Where a click on the hint drawn in `ui` leaves word for [`show_card`], in the area above it.
pub(super) fn card_wanted(ui: &Ui) -> Id {
    ui.scope_id().with("ledger-card-wanted")
}

/// Scrolls to the card drawn from `top` to where `ui` is now, when the hint was clicked.
pub(super) fn show_card(ui: &Ui, top: f32, wanted: Id) {
    if ui.data_mut(|d| d.remove_temp::<bool>(wanted)).is_some() {
        let foot = egui::Rect::from_min_max(
            egui::pos2(ui.max_rect().left(), top),
            egui::pos2(ui.max_rect().right(), ui.cursor().top()),
        );
        ui.scroll_to_rect(foot, Some(Align::BOTTOM));
    }
}

/// While the card under a long ledger's table is out of sight, says that it is there and how to
/// reach it, under `shown`, the part of the page the area above shows. A click, or Enter on the
/// hint, scrolls to the card, whose top was drawn at `card_top` (round s111).
#[allow(clippy::float_arithmetic, reason = "layout in points")]
pub(super) fn hint_below(ui: &mut Ui, shown: egui::Rect, card_top: f32) {
    // A line's height of the card is not yet a card in sight.
    if card_top + T_ROW_HEIGHT <= shown.bottom() {
        return;
    }
    let t = tokens(ui);
    let words = RichText::new(crate::i18n::t("s111.ledger.card_below"))
        .size(TEXT_META)
        .color(t.text_2);
    let wanted = card_wanted(ui);
    if ui.add(egui::Button::new(words).frame(false)).clicked() {
        ui.data_mut(|d| d.insert_temp(wanted, true));
        ui.ctx().request_repaint();
    }
}

/// One `label  value` line in the `table.t` rules.
fn prop_row(ui: &mut Ui, label: &str, value: &str) {
    let t = tokens(ui);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, T_ROW_HEIGHT), egui::Sense::hover());
    table::paint_row(
        ui,
        rect,
        RowState {
            selected: false,
            hovered: false,
            sub: false,
        },
    );
    let left = egui::Rect::from_min_max(rect.min, egui::pos2(rect.left() + 110.0, rect.bottom()));
    let right = egui::Rect::from_min_max(egui::pos2(rect.left() + 110.0, rect.top()), rect.max);
    table::paint_cell_text(
        ui,
        left,
        1.0,
        label,
        egui::FontId::proportional(TEXT_META + 1.0),
        t.text_2,
        CellPlace::Left(table::CELL_PAD_X),
    );
    table::paint_cell_text(
        ui,
        right,
        1.0,
        value,
        egui::FontId::proportional(TEXT_BODY),
        t.text,
        CellPlace::Left(table::CELL_PAD_X),
    );
}
