//! What a supplier's bill needs from the person, drawn on the draft card of the bill photo screen
//! (round s112; mock states `ai.purchase-bill.bill-*`): the supplier's ledger, the place of supply,
//! the day to enter it on, the company's GSTIN, reverse charge, tax ledgers, item rows, a bill that
//! may be in the books already, and the printed figures beside the engine's.
//!
//! Nothing is worked out here. Each control gives a [`Pick`]; the engine checks the draft again
//! after every one.

use egui::{ComboBox, Grid, Id, Key, Label, PopupCloseBehavior, RichText, TextEdit, Ui};
use ledgerly_api::{
    BillCheck, DraftDiscount, DraftEdits, DraftField, PrintedFigure, TaxLedgerQuestion,
    VoucherDraft, printed_place,
};
use ledgerly_core::{Date, FinancialYear, Gstin, LedgerId, StateCode, StockItemId, VoucherId};
use ledgerly_model::Books;

use crate::i18n::Tr;
use crate::screens::item_invoice::{parse_place, place_label};
use crate::screens::voucher_entry::{format_entry_date, parse_entry_date};
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::icon::{Icon, icon};
use crate::ui::note::{NoteKind, note};
use crate::ui::prov::{ProvKind, prov};
use crate::ui::{format, para_text, tokens};

/// How many choices a list shows before it offers a box to type in.
const LIST_WITHOUT_FILTER: usize = 10;
/// The card's width from which three fields stand side by side.
const THREE_COLUMNS: f32 = 600.0;
/// The gap between two fields side by side.
const FIELD_GAP: f32 = 24.0;
/// The width of a column of amounts.
const NUMBER_WIDTH: f32 = 90.0;

/// What the person did on the card.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Pick {
    /// A ledger for the draft line at this index.
    Ledger(usize, LedgerId),
    /// A value read from the bill, checked against the photo.
    Confirm(DraftField),
    /// The supplier's ledger.
    Supplier(LedgerId),
    /// Create the supplier from the bill.
    NewSupplier,
    /// The place of supply; `None` clears the one typed.
    Place(Option<StateCode>),
    /// The day to enter the purchase on; `None` is the bill's own.
    EnterOn(Option<Date>),
    /// Which of the company's GSTINs the bill is made out to.
    Registration(Gstin),
    /// Whether reverse charge applies.
    ReverseCharge(bool),
    /// The date of supply under reverse charge.
    SupplyDate(Date),
    /// The ledger of a tax head several fit.
    TaxLedger(Box<TaxLedgerQuestion>, LedgerId),
    /// These vouchers are other bills.
    OtherBill(Vec<VoucherId>),
    /// The name of the bill reference.
    BillName(String),
    /// Open this voucher.
    OpenVoucher(VoucherId),
    /// The purchase ledger of the item rows.
    Account(LedgerId),
    /// The stock item of a row.
    Item(usize, StockItemId),
    /// Create the item of a row.
    NewItem(usize),
    /// The quantity of a row that prints no unit is in the item's.
    UnitChecked(usize),
    /// Enter the value on a ledger and keep the rows out of stock.
    ByLedger(bool),
}

impl Pick {
    /// Puts the answer in `edits`; `false` for one that is not an edit (a form or a voucher to
    /// open).
    pub(crate) fn apply(self, edits: &mut DraftEdits) -> bool {
        let bill = &mut edits.bill;
        match self {
            Pick::Ledger(line, ledger) => {
                edits.line_ledgers.retain(|&(n, _)| n != line);
                edits.line_ledgers.push((line, ledger));
            }
            Pick::Confirm(field) => {
                if !edits.confirmed.contains(&field) {
                    edits.confirmed.push(field);
                }
            }
            Pick::Supplier(id) => bill.party = Some(id),
            Pick::Place(place) => edits.place_of_supply = place,
            Pick::EnterOn(date) => edits.date = date,
            Pick::Registration(gstin) => bill.registration = Some(gstin),
            Pick::ReverseCharge(on) => {
                bill.reverse_charge = Some(on);
                if !on {
                    bill.supply_date = None;
                }
            }
            Pick::SupplyDate(date) => bill.supply_date = Some(date),
            Pick::TaxLedger(question, ledger) => {
                let picks = std::mem::take(&mut bill.tax_ledgers);
                bill.tax_ledgers = picks.answering(&question, Some(ledger));
            }
            Pick::OtherBill(vouchers) => bill.other_bills = vouchers,
            Pick::BillName(name) => bill.bill_name = Some(name).filter(|n| !n.is_empty()),
            Pick::Account(id) => bill.account = Some(id),
            Pick::Item(row, item) => {
                bill.items.retain(|&(n, _)| n != row);
                bill.items.push((row, item));
                // Another item may be kept in another unit.
                bill.units_checked.retain(|&n| n != row);
            }
            Pick::UnitChecked(row) => bill.units_checked.push(row),
            Pick::ByLedger(on) => bill.by_ledger = on,
            Pick::NewSupplier | Pick::NewItem(_) | Pick::OpenVoucher(_) => return false,
        }
        true
    }
}

/// The company's masters the lists choose from.
#[derive(Debug, Clone, Default)]
pub(crate) struct Lists {
    /// Whether the company has GST.
    pub(crate) gst: bool,
    /// The start of its financial year, to read a day typed without one.
    pub(crate) fy: Option<FinancialYear>,
    /// Ledgers with a supplier's details.
    pub(crate) suppliers: Vec<(LedgerId, String)>,
    /// Ledgers a purchase's value can go to.
    pub(crate) accounts: Vec<(LedgerId, String)>,
    /// Stock items.
    pub(crate) items: Vec<(StockItemId, String)>,
    /// The unit of each stock item.
    pub(crate) units: Vec<(StockItemId, String)>,
    /// The company's GSTINs, when it has several.
    pub(crate) gstins: Vec<(Gstin, String)>,
}

impl Lists {
    /// The lists of `books`, each in the order of its names.
    pub(crate) fn of(books: &Books) -> Self {
        let masters = &books.masters;
        let sorted = |mut v: Vec<(LedgerId, String)>| {
            v.sort_by(|a, b| a.1.cmp(&b.1));
            v
        };
        let ledgers = |keep: &dyn Fn(&ledgerly_model::Ledger) -> bool| {
            sorted(
                masters
                    .ledgers
                    .values()
                    .filter(|l| keep(l))
                    .map(|l| (l.id, l.name.clone()))
                    .collect(),
            )
        };
        let mut items: Vec<_> = masters
            .stock_items
            .values()
            .map(|i| (i.id, i.name.clone()))
            .collect();
        items.sort_by(|a, b| a.1.cmp(&b.1));
        let registrations = &books.company.registrations;
        Self {
            gst: books.company.features.gst,
            fy: Some(FinancialYear {
                start: books.company.fy_start,
            }),
            suppliers: ledgers(&|l| l.party.is_some()),
            accounts: ledgers(&|l| {
                l.party.is_none() && l.bank.is_none() && l.reserved.is_none() && l.tax.is_none()
            }),
            items,
            units: masters
                .stock_items
                .values()
                .filter_map(|i| Some((i.id, masters.units.get(&i.unit)?.symbol.clone())))
                .collect(),
            gstins: registrations
                .iter()
                .filter(|_| books.company.features.gst && registrations.len() > 1)
                .map(|r| (r.gstin.clone(), format!("{} {}", r.gstin, r.state.name())))
                .collect(),
        }
    }
}

/// The boxes being typed in, and why the last text in one was not read.
#[derive(Debug, Clone, Default)]
pub(crate) struct Texts {
    place: String,
    enter_on: String,
    supply_date: String,
    bill_name: String,
    refused: Option<(&'static str, String)>,
}

impl Texts {
    /// The boxes for a draft with these edits.
    pub(crate) fn of(edits: &DraftEdits) -> Self {
        let day = |d: Option<Date>| d.map(format_entry_date).unwrap_or_default();
        Self {
            place: edits.place_of_supply.map(place_label).unwrap_or_default(),
            enter_on: day(edits.date),
            supply_date: day(edits.bill.supply_date),
            bill_name: edits.bill.bill_name.clone().unwrap_or_default(),
            refused: None,
        }
    }
}

/// What the card has of the bill.
pub(crate) struct Bill<'a> {
    pub(crate) id: u64,
    pub(crate) draft: &'a VoucherDraft,
    pub(crate) edits: &'a DraftEdits,
    pub(crate) lists: &'a Lists,
    pub(crate) check: &'a BillCheck,
    /// The draft field the check is blocked on.
    pub(crate) blocked: Option<&'a str>,
    /// Whether the draft still waits for the person.
    pub(crate) open: bool,
}

impl Bill<'_> {
    /// Whether the bill is entered by its item rows.
    pub(crate) fn by_items(&self) -> bool {
        !self.edits.bill.by_ledger && self.has_rows()
    }

    fn has_rows(&self) -> bool {
        !self.draft.items.is_empty() || self.draft.item_rows_seen.is_some_and(|n| n > 0)
    }

    /// The supplier's ledger, chosen or matched.
    pub(crate) fn party(&self) -> Option<LedgerId> {
        self.edits.bill.party.or(self.draft.party)
    }

    /// The first row with no stock item.
    pub(crate) fn row_without_item(&self) -> Option<usize> {
        (0..self.draft.items.len()).find(|&n| self.item_of(n).is_none())
    }

    fn item_of(&self, row: usize) -> Option<StockItemId> {
        self.edits
            .bill
            .items
            .iter()
            .rev()
            .find(|(n, _)| *n == row)
            .map(|(_, id)| *id)
            .or_else(|| self.draft.items.get(row)?.stock_item)
    }

    fn blocked_on(&self, field: &str) -> bool {
        self.blocked == Some(field)
    }
}

fn caption(ui: &mut Ui, text: &str) {
    let t = tokens(ui);
    ui.label(RichText::new(text).size(TEXT_META).color(t.text_3));
}

fn hint(ui: &mut Ui, text: &str) {
    let t = tokens(ui);
    ui.add(Label::new(para_text(text, TEXT_META, t.text_2)).wrap());
}

/// A list to choose from, with a box to type in when it is long: Enter there takes the first match.
pub(crate) fn choose<T: Clone>(
    ui: &mut Ui,
    (id, name): (Id, &str),
    shown: &str,
    width: f32,
    choices: &[(T, String)],
) -> Option<T> {
    let mut chose = None;
    let filter_id = id.with("filter");
    let was: Option<String> = ui.data(|d| d.get_temp(filter_id));
    let answer = ComboBox::from_id_salt(id)
        .selected_text(shown)
        .width(width)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            let mut filter = was.clone().unwrap_or_default();
            let mut entered = false;
            if choices.len() > LIST_WITHOUT_FILTER {
                let typed = ui.add(TextEdit::singleline(&mut filter).desired_width(width));
                if was.is_none() {
                    typed.request_focus();
                }
                entered = typed.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            }
            ui.data_mut(|d| d.insert_temp(filter_id, filter.clone()));
            let wanted = filter.trim().to_lowercase();
            for (value, label) in choices
                .iter()
                .filter(|(_, label)| label.to_lowercase().contains(&wanted))
            {
                if ui.selectable_label(label == shown, label).clicked() || entered {
                    chose = Some(value.clone());
                    ui.close();
                    break;
                }
            }
        });
    if answer.inner.is_none() {
        ui.data_mut(|d| d.remove::<String>(filter_id));
    }
    answer.response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::ComboBox, true, format!("{name}: {shown}"))
    });
    chose
}

/// A one-line box read when it is left or on Enter.
fn typed(ui: &mut Ui, id: Id, name: &str, text: &mut String, placeholder: &str) -> bool {
    let answer = ui.add(
        TextEdit::singleline(text)
            .id(id)
            .hint_text(placeholder)
            .desired_width(200.0),
    );
    answer.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
    answer.lost_focus()
}

fn refused(ui: &mut Ui, texts: &Texts, field: &str) {
    if let Some((_, why)) = texts.refused.as_ref().filter(|(f, _)| *f == field) {
        let bad = tokens(ui).bad;
        ui.add(Label::new(para_text(why, TEXT_META, bad)).wrap());
    }
}

/// How many of the card's fields stand side by side in its width,
/// and how wide each is.
#[expect(
    clippy::float_arithmetic,
    reason = "layout: the card's width less the gaps, shared out"
)]
pub(crate) fn columns(ui: &Ui) -> (usize, f32) {
    let width = ui.available_width();
    if width >= THREE_COLUMNS {
        (3, (width - 2.0 * FIELD_GAP) / 3.0)
    } else {
        (2, (width - FIELD_GAP) / 2.0)
    }
}

/// An amount at the right of its column.
fn number(ui: &mut Ui, text: RichText) {
    let size = egui::vec2(NUMBER_WIDTH, ui.spacing().interact_size.y);
    // In a cell of its own a grid puts it at the top of the row and keeps its width.
    ui.vertical(|ui| {
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let cell = egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center));
        ui.scope_builder(cell, |ui| ui.label(text));
    });
}

/// The supplier's ledger, the place of supply, the day it is entered on and the other questions, in
/// two columns.
pub(crate) fn questions(ui: &mut Ui, bill: &Bill<'_>, texts: &mut Texts, tr: &Tr) -> Option<Pick> {
    let mut pick = None;
    ui.add_enabled_ui(bill.open, |ui| {
        let (columns, width) = columns(ui);
        // Each question keeps its own width, so none is squeezed by the next.
        let cell = |ui: &mut Ui, add: &mut dyn FnMut(&mut Ui) -> Option<Pick>| {
            ui.vertical(|ui| {
                ui.set_width(width);
                add(ui)
            })
            .inner
        };
        Grid::new(("bill-questions", bill.id))
            .num_columns(columns)
            .spacing([24.0, 8.0])
            .show(ui, |ui| {
                pick = cell(ui, &mut |ui| supplier(ui, bill, tr)).or(pick.take());
                if bill.lists.gst {
                    pick = cell(ui, &mut |ui| place(ui, bill, texts, tr)).or(pick.take());
                    if columns < 3 {
                        ui.end_row();
                    }
                }
                pick = cell(ui, &mut |ui| enter_on(ui, bill, texts, tr)).or(pick.take());
                if columns >= 3 && !bill.lists.gstins.is_empty() {
                    ui.end_row();
                }
                if !bill.lists.gstins.is_empty() {
                    pick = cell(ui, &mut |ui| registration(ui, bill, tr)).or(pick.take());
                }
                ui.end_row();
            });
        pick = reverse_charge(ui, bill, texts, tr).or(pick.take());
        for question in &bill.check.tax_questions {
            ui.add_space(6.0);
            pick = tax_ledger(ui, bill, question, tr).or(pick.take());
        }
        if bill.blocked_on("bill") || bill.edits.bill.bill_name.is_some() {
            ui.add_space(6.0);
            pick = bill_name(ui, bill, texts, tr).or(pick.take());
        }
    });
    pick
}

fn supplier(ui: &mut Ui, bill: &Bill<'_>, tr: &Tr) -> Option<Pick> {
    let label = tr.t("s112.supplier_ledger");
    caption(ui, &label);
    let held = bill.party().and_then(|id| {
        let mut all = bill.lists.suppliers.iter();
        all.find(|(l, _)| *l == id).map(|(_, name)| name.clone())
    });
    let shown = held.clone().unwrap_or_else(|| tr.lit("Choose a ledger"));
    let id = Id::unique(("bill-supplier", bill.id));
    let mut pick =
        choose(ui, (id, &label), &shown, 200.0, &bill.lists.suppliers).map(Pick::Supplier);
    if held.is_none()
        && button(
            ui,
            &tr.t("s112.new_supplier"),
            Some("Alt+C"),
            ButtonKind::Secondary,
        )
        .clicked()
    {
        pick = Some(Pick::NewSupplier);
    }
    pick
}

fn place(ui: &mut Ui, bill: &Bill<'_>, texts: &mut Texts, tr: &Tr) -> Option<Pick> {
    let label = tr.t("s112.place");
    caption(ui, &label);
    let printed = bill.draft.place_of_supply.as_ref();
    let mut pick = None;
    let id = Id::unique(("bill-place", bill.id));
    if typed(ui, id, &label, &mut texts.place, &tr.t("s112.place_hint")) {
        texts.refused = None;
        if texts.place.trim().is_empty() {
            pick = Some(Pick::Place(None));
        } else {
            match parse_place(&texts.place) {
                Ok(state) => {
                    texts.place = place_label(state);
                    pick = Some(Pick::Place(Some(state)));
                }
                Err(why) => texts.refused = Some(("place", why.to_string())),
            }
        }
        pick = pick.filter(|p| *p != Pick::Place(bill.edits.place_of_supply));
    }
    refused(ui, texts, "place");
    if let Some(printed) = printed {
        ui.horizontal_wrapped(|ui| {
            hint(
                ui,
                &tr.tf("s112.place_printed", &[("place", &printed.value)]),
            );
            let field = DraftField::PlaceOfSupply;
            let usable = printed_place(&printed.value).is_some();
            if bill.edits.confirmed.contains(&field) {
                let _ = prov(ui, ProvKind::YouConfirmed);
            } else if usable && bill.edits.place_of_supply.is_none() {
                pick = confirm_button(ui, field, tr).or(pick.take());
            }
        });
    }
    pick
}

fn enter_on(ui: &mut Ui, bill: &Bill<'_>, texts: &mut Texts, tr: &Tr) -> Option<Pick> {
    let label = tr.t("s112.enter_on");
    caption(ui, &label);
    let own = bill
        .draft
        .date
        .as_ref()
        .map(|d| format_entry_date(d.value))
        .unwrap_or_default();
    let mut pick = None;
    let id = Id::unique(("bill-enter-on", bill.id));
    if typed(ui, id, &label, &mut texts.enter_on, &own) {
        pick = read_day(
            &mut texts.enter_on,
            bill.lists.fy,
            &mut texts.refused,
            "enter",
        )
        .map(Pick::EnterOn)
        .filter(|p| *p != Pick::EnterOn(bill.edits.date));
    }
    refused(ui, texts, "enter");
    pick
}

/// The day typed in `text`: `Some(None)` when it was cleared, `None` when it is no day.
fn read_day(
    text: &mut String,
    fy: Option<FinancialYear>,
    refused: &mut Option<(&'static str, String)>,
    field: &'static str,
) -> Option<Option<Date>> {
    *refused = None;
    if text.trim().is_empty() {
        return Some(None);
    }
    match parse_entry_date(text, fy?) {
        Ok(date) => {
            *text = format_entry_date(date);
            Some(Some(date))
        }
        Err(why) => {
            *refused = Some((field, why.to_string()));
            None
        }
    }
}

fn registration(ui: &mut Ui, bill: &Bill<'_>, tr: &Tr) -> Option<Pick> {
    let label = tr.t("s112.made_out_to");
    caption(ui, &label);
    let chosen = bill.edits.bill.registration.as_ref();
    let shown = bill
        .lists
        .gstins
        .iter()
        .find(|(g, _)| Some(g) == chosen)
        .map_or_else(|| tr.t("s112.choose_gstin"), |(_, name)| name.clone());
    let id = Id::unique(("bill-gstin", bill.id));
    choose(ui, (id, &label), &shown, 200.0, &bill.lists.gstins).map(Pick::Registration)
}

fn reverse_charge(ui: &mut Ui, bill: &Bill<'_>, texts: &mut Texts, tr: &Tr) -> Option<Pick> {
    let asked = bill.blocked_on("reverse_charge");
    let marked = bill.edits.bill.reverse_charge;
    let dated = bill.blocked_on("supply_date") || marked == Some(true);
    if !asked && !dated && marked.is_none() {
        return None;
    }
    let mut pick = None;
    ui.add_space(8.0);
    let mut applies = marked == Some(true) || (marked.is_none() && dated);
    let was = applies;
    ui.horizontal_wrapped(|ui| {
        if asked {
            if button(ui, &tr.t("s112.rcm_yes"), None, ButtonKind::Secondary).clicked() {
                pick = Some(Pick::ReverseCharge(true));
            }
            if button(ui, &tr.t("s112.rcm_no"), None, ButtonKind::Secondary).clicked() {
                pick = Some(Pick::ReverseCharge(false));
            }
        } else {
            ui.checkbox(&mut applies, tr.t("s112.rcm_applies"));
            if applies != was {
                pick = Some(Pick::ReverseCharge(applies));
            }
        }
    });
    if dated {
        let label = tr.t("s112.supply_date");
        caption(ui, &label);
        let id = Id::unique(("bill-supply-date", bill.id));
        if typed(ui, id, &label, &mut texts.supply_date, "dd-mm-yyyy") {
            let day = read_day(
                &mut texts.supply_date,
                bill.lists.fy,
                &mut texts.refused,
                "supply",
            );
            if let Some(Some(date)) = day
                && bill.edits.bill.supply_date != Some(date)
            {
                pick = Some(Pick::SupplyDate(date));
            }
        }
        refused(ui, texts, "supply");
    }
    pick
}

fn tax_ledger(ui: &mut Ui, bill: &Bill<'_>, question: &TaxLedgerQuestion, tr: &Tr) -> Option<Pick> {
    let label = tr.tf("s112.tax_ledger", &[("head", &question.head)]);
    caption(ui, &label);
    let choices: Vec<(LedgerId, String)> = question
        .candidates
        .iter()
        .map(|c| (c.id, c.name.clone()))
        .collect();
    let shown = choices
        .iter()
        .find(|(id, _)| Some(*id) == question.chosen)
        .map_or_else(|| tr.lit("Choose a ledger"), |(_, name)| name.clone());
    let id = Id::unique(("bill-tax", bill.id, &question.head));
    choose(ui, (id, &label), &shown, 200.0, &choices)
        .map(|ledger| Pick::TaxLedger(Box::new(question.clone()), ledger))
}

fn bill_name(ui: &mut Ui, bill: &Bill<'_>, texts: &mut Texts, tr: &Tr) -> Option<Pick> {
    let label = tr.t("s112.bill_name");
    caption(ui, &label);
    let own = bill
        .draft
        .invoice_number
        .as_ref()
        .map(|n| n.value.clone())
        .unwrap_or_default();
    let id = Id::unique(("bill-name", bill.id));
    let left = typed(ui, id, &label, &mut texts.bill_name, &own);
    let name = texts.bill_name.trim().to_owned();
    (left && name != bill.edits.bill.bill_name.clone().unwrap_or_default())
        .then_some(Pick::BillName(name))
}

/// The note above the card for a bill that may be in the books already.
pub(crate) fn same_bill_note(ui: &mut Ui, bill: &Bill<'_>, tr: &Tr) -> Option<Pick> {
    let same = bill.check.same_bill.first()?;
    if !bill.open || bill.edits.bill.other_bills.contains(&same.voucher) {
        return None;
    }
    let mut pick = None;
    let date = format::date(same.date);
    note(
        ui,
        NoteKind::Warn,
        &format!(
            "{}\n{}",
            tr.t("s112.same_title"),
            tr.tf(
                "s112.same_line",
                &[("voucher", &same.name), ("date", &date)]
            )
        ),
    );
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if button(ui, &tr.t("s112.another_bill"), None, ButtonKind::Secondary).clicked() {
            let all = bill.check.same_bill.iter().map(|s| s.voucher).collect();
            pick = Some(Pick::OtherBill(all));
        }
        let open = tr.tf("s112.open_voucher", &[("voucher", &same.name)]);
        if button(ui, &open, None, ButtonKind::Secondary).clicked() {
            pick = Some(Pick::OpenVoucher(same.voucher));
        }
    });
    ui.add_space(8.0);
    pick
}

/// The item rows, or the choice to enter the bill by its rows after all.
pub(crate) fn item_rows(
    ui: &mut Ui,
    bill: &Bill<'_>,
    review: &[DraftField],
    tr: &Tr,
) -> Option<Pick> {
    if !bill.has_rows() {
        return None;
    }
    let mut pick = None;
    ui.add_enabled_ui(bill.open, |ui| {
        // With no row read there is nothing to choose: the checks say what to do.
        if bill.by_items() && !bill.draft.items.is_empty() {
            ui.add_space(10.0);
            ui.label(RichText::new(tr.t("s112.rows")).size(TEXT_BODY).strong());
            pick = rows_table(ui, bill, review, tr);
            ui.add_space(8.0);
            let label = tr.t("s112.purchase_ledger");
            ui.horizontal_wrapped(|ui| {
                caption(ui, &label);
                let shown = bill
                    .lists
                    .accounts
                    .iter()
                    .find(|(id, _)| Some(*id) == bill.edits.bill.account)
                    .map_or_else(|| tr.lit("Choose a ledger"), |(_, name)| name.clone());
                let id = Id::unique(("bill-account", bill.id));
                pick = choose(ui, (id, &label), &shown, 200.0, &bill.lists.accounts)
                    .map(Pick::Account)
                    .or(pick.take());
            });
        }
        ui.add_space(6.0);
        let mut by_ledger = bill.edits.bill.by_ledger;
        if ui
            .checkbox(&mut by_ledger, tr.t("s112.by_ledger"))
            .changed()
        {
            pick = Some(Pick::ByLedger(by_ledger));
        }
    });
    pick
}

/// What the quantity, the rate and the amount leave for the item.
#[expect(
    clippy::float_arithmetic,
    reason = "layout: the card's width less the other columns"
)]
fn item_width(ui: &Ui) -> f32 {
    (ui.available_width() - 3.0 * NUMBER_WIDTH - 60.0).clamp(170.0, 330.0)
}

fn rows_table(ui: &mut Ui, bill: &Bill<'_>, review: &[DraftField], tr: &Tr) -> Option<Pick> {
    let mut pick = None;
    let first_open = bill.row_without_item();
    let item_width = item_width(ui);
    Grid::new(("bill-rows", bill.id))
        .num_columns(4)
        .spacing([14.0, 8.0])
        .show(ui, |ui| {
            caption(ui, &tr.t("s112.item"));
            caption(ui, &tr.t("s112.qty"));
            let faint = tokens(ui).text_3;
            for key in ["s112.rate", "s112.amount"] {
                number(ui, RichText::new(tr.t(key)).size(TEXT_META).color(faint));
            }
            ui.end_row();
            for (n, row) in bill.draft.items.iter().enumerate() {
                let held = bill.item_of(n);
                ui.vertical(|ui| {
                    ui.set_width(item_width);
                    pick = row_item(ui, bill, n, first_open, tr).or(pick.take());
                    ui.horizontal_wrapped(|ui| {
                        let field = DraftField::Item(n);
                        if !review.contains(&field) {
                            let _ = prov(ui, ProvKind::FromBill);
                        } else if bill.edits.confirmed.contains(&field) {
                            let _ = prov(ui, ProvKind::YouConfirmed);
                        } else {
                            let _ = prov(ui, ProvKind::NeedsReview);
                            if bill.open {
                                pick = confirm_button(ui, field, tr).or(pick.take());
                            }
                        }
                    });
                    // Under its tag: the name read can be longer than the column.
                    hint(ui, &tr.tf("s112.read_as", &[("name", &row.name.value)]));
                });
                ui.vertical(|ui| pick = quantity(ui, bill, n, held, tr).or(pick.take()));
                let unread = || tr.lit("Not read");
                ui.vertical(|ui| {
                    let rate = row.rate.as_ref();
                    let rate = rate.map_or_else(unread, |r| rate_text(r.value.0));
                    number(ui, RichText::new(rate));
                    if let Some(less) = &row.discount {
                        let off = match less.value {
                            DraftDiscount::Percent(p) => format!("{}%", p.0.normalize()),
                            DraftDiscount::Amount(a) => format::amount(a),
                        };
                        hint(ui, &tr.tf("s112.less", &[("discount", &off)]));
                    }
                    if let Some(rate) = &row.gst_rate {
                        let rate = rate.value.0.normalize().to_string();
                        hint(ui, &tr.tf("s112.gst_rate", &[("rate", &rate)]));
                    }
                });
                let amount = row.amount.as_ref();
                let amount = amount.map_or_else(unread, |a| format::amount(a.value));
                number(ui, RichText::new(amount));
                ui.end_row();
            }
        });
    pick
}

/// The stock item of a row, with the button that creates it. Alt+C is for the first row without one.
fn row_item(
    ui: &mut Ui,
    bill: &Bill<'_>,
    n: usize,
    first_open: Option<usize>,
    tr: &Tr,
) -> Option<Pick> {
    let held = bill.item_of(n);
    let shown = bill
        .lists
        .items
        .iter()
        .find(|(id, _)| Some(*id) == held)
        .map_or_else(|| tr.t("s112.choose_item"), |(_, name)| name.clone());
    let number = n.saturating_add(1).to_string();
    let label = tr.tf("s112.item_of_row", &[("row", &number)]);
    let id = Id::unique(("bill-item", bill.id, n));
    let mut pick = None;
    ui.horizontal_wrapped(|ui| {
        pick = choose(ui, (id, &label), &shown, 160.0, &bill.lists.items)
            .map(|item| Pick::Item(n, item));
        if held.is_none() {
            let key = (first_open == Some(n)).then_some("Alt+C");
            if button(ui, &tr.t("s112.create_item"), key, ButtonKind::Secondary).clicked() {
                pick = Some(Pick::NewItem(n));
            }
        }
    });
    pick
}

/// A rate as the bill has it: to the paisa, or with the more decimals it is printed with.
fn rate_text(rate: ledgerly_core::Decimal) -> String {
    ledgerly_core::round_rupees_to_paise(rate, ledgerly_core::RoundingRule::HalfUpToPaise)
        .ok()
        .filter(|p| p.to_rupees() == rate)
        .map_or_else(|| rate.normalize().to_string(), format::amount)
}

/// The quantity with the unit the bill prints, or the question whether it is in the item's.
fn quantity(
    ui: &mut Ui,
    bill: &Bill<'_>,
    n: usize,
    held: Option<StockItemId>,
    tr: &Tr,
) -> Option<Pick> {
    let row = bill.draft.items.get(n)?;
    let qty = row
        .qty
        .as_ref()
        .map_or_else(|| tr.lit("Not read"), |q| q.value.0.normalize().to_string());
    if let Some(unit) = &row.unit {
        ui.label(format!("{qty} {}", unit.value));
        return None;
    }
    let unit = bill
        .lists
        .units
        .iter()
        .find(|(id, _)| Some(*id) == held)
        .map(|(_, unit)| unit.clone());
    let Some(unit) = unit else {
        ui.label(qty);
        return None;
    };
    if bill.edits.bill.units_checked.contains(&n) {
        ui.label(format!("{qty} {unit}"));
        let _ = prov(ui, ProvKind::YouConfirmed);
        return None;
    }
    ui.label(qty);
    let label = tr.tf("s112.unit_is", &[("unit", &unit)]);
    button(ui, &label, None, ButtonKind::Secondary)
        .clicked()
        .then_some(Pick::UnitChecked(n))
}

/// The key a Confirm button waits for the keyboard under.
fn focus_flag() -> Id {
    Id::unique("bill-confirm-focus")
}

/// The key that holds which value's Confirm button has the keyboard.
fn focused_flag() -> Id {
    Id::unique("bill-confirm-focused")
}

/// Makes the next Confirm button drawn take the keyboard, so a bill is confirmed value by value
/// with Space.
pub(crate) fn focus_next_confirm(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(focus_flag(), true));
}

/// Forgets a focus nobody took: every value is confirmed.
pub(crate) fn drop_confirm_focus(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<bool>(focus_flag()));
}

/// The value whose Confirm button has the keyboard or the pointer, since the last call.
pub(crate) fn take_hot(ctx: &egui::Context) -> Option<(DraftField, bool)> {
    ctx.data_mut(|d| {
        let held = d.get_temp(focused_flag());
        d.remove::<(DraftField, bool)>(focused_flag());
        held
    })
}

/// The Confirm button of a value that needs review.
pub(crate) fn confirm_button(ui: &mut Ui, field: DraftField, tr: &Tr) -> Option<Pick> {
    let text = format!("\u{2713} {}", tr.lit("Confirm"));
    let answer = ui
        .add(egui::Button::new(RichText::new(text).size(TEXT_META)).small())
        .on_hover_text(tr.lit("Confirm this value"));
    let wanted = ui.data_mut(|d| d.remove_temp::<bool>(focus_flag()));
    if wanted.is_some() {
        answer.request_focus();
        answer.scroll_to_me(None);
    }
    // Asked before the data is locked: the answer reads the same context.
    let focused = answer.has_focus();
    if focused || answer.hovered() {
        ui.data_mut(|d| d.insert_temp(focused_flag(), (field, focused)));
    }
    answer.clicked().then_some(Pick::Confirm(field))
}

/// Each printed figure beside the engine's.
pub(crate) fn figures(ui: &mut Ui, bill: &Bill<'_>, tr: &Tr) {
    if bill.check.figures.is_empty() {
        return;
    }
    let t = tokens(ui);
    ui.add_space(10.0);
    Grid::new(("bill-figures", bill.id))
        .num_columns(4)
        .spacing([24.0, 6.0])
        .min_col_width(60.0)
        .show(ui, |ui| {
            caption(ui, &tr.t("s112.figure"));
            let on_bill = RichText::new(tr.t("s112.on_bill"));
            number(ui, on_bill.size(TEXT_META).color(t.text_3));
            let engine = RichText::new(tr.t("s112.engine"));
            number(ui, engine.size(TEXT_META).color(t.text_3));
            let _ = prov(ui, ProvKind::Engine);
            ui.end_row();
            for figure in &bill.check.figures {
                let color = if figure.differs() { t.bad } else { t.text };
                ui.label(figure_name(figure, tr));
                let printed = figure
                    .printed
                    .map_or_else(|| tr.lit("Not read"), format::amount);
                number(ui, RichText::new(printed).color(color));
                let engine = format::amount(figure.engine);
                number(ui, RichText::new(engine).color(color));
                if figure.differs() {
                    icon(ui, Icon::X, t.bad);
                } else {
                    icon(ui, Icon::Check, t.ok);
                }
                ui.end_row();
            }
        });
}

/// The name of a figure: a tax head is the law's own abbreviation.
fn figure_name(figure: &PrintedFigure, tr: &Tr) -> String {
    match figure.field.as_str() {
        "taxable_value" => tr.t("s112.fig.taxable"),
        "document_tax" => tr.t("s112.fig.tax"),
        "document_total" => tr.t("s112.fig.total"),
        "round_off" => tr.t("s112.fig.round_off"),
        _ => figure.label.clone(),
    }
}

/// The lines under the card about what the purchase does: the figures agree, the bill it opens, the
/// tax deducted, and what the person should know.
pub(crate) fn outcome_lines(bill: &Bill<'_>, tr: &Tr) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    if bill.blocked.is_none() && !bill.check.figures.is_empty() {
        out.push((true, tr.t("s112.all_agree")));
    }
    for (name, amount) in &bill.check.tax_at_source {
        let amount = format::amount(*amount);
        out.push((
            true,
            tr.tf("s112.deducted", &[("ledger", name), ("amount", &amount)]),
        ));
    }
    if let Some(opened) = bill.check.bill.as_ref().filter(|_| bill.blocked.is_none()) {
        let amount = format::amount(opened.amount);
        let name = if opened.name.trim().is_empty() {
            tr.t("s112.voucher_number")
        } else {
            opened.name.clone()
        };
        out.push((
            true,
            match opened.due {
                Some(due) => tr.tf(
                    "s112.opens_due",
                    &[
                        ("bill", &name),
                        ("amount", &amount),
                        ("due", &format::date(due)),
                    ],
                ),
                None => tr.tf("s112.opens", &[("bill", &name), ("amount", &amount)]),
            },
        ));
    }
    out.extend(bill.check.notes.iter().map(|n| (false, n.clone())));
    out
}
