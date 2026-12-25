//! Drawing of the master forms, laid out as the mock's voucher sheet (`design/mock-v2/index.html`
//! lines 233-241 and 1802-1812): fields in a grid of four columns, each with its label above it,
//! a wide field taking two columns (`.fld.span2`).
//!
//! Drawing only: every edit goes straight into the draft, and nothing is checked here. The
//! checks live in [`super::draft`], so the same rules apply to a click and to a test.
//!
//! Enter in a one-line field moves to the next field and Shift+Enter to the previous one
//! (index.html:1831 "Enter Next field"; 1344 "Shift+Enter Previous"), as Tab and Shift+Tab do. A
//! multi-line field keeps Enter for a new line.

use egui::{Align, Align2, FontId, Id, Layout, RichText, Ui, vec2};
use ledgerly_core::{DrCr, StateCode};
use ledgerly_model::{
    EnterpriseClass, Masters, Nature, NatureOfTransaction, NumberingMethod, RegistrationType,
    Renumbering, RestartPeriod, TaxLedgerKind, Taxability, ValuationMethod,
};

use super::draft::{
    BankDraft, ClosingRow, CostCentreDraft, GroupDraft, GstDraft, LedgerDraft, MasterDraft,
    PartyDraft, StandardPriceRow, StockItemDraft, TaxDraft, TreeDraft, UnitDraft, VoucherTypeDraft,
};
use super::party_terms::{Stored, TermsDraft};
use super::view::{GstinCheck, UinCheck, check_gstin, check_uin, gstin_hint, uin_hint};
use crate::screens::msme_suppliers::class_label;
use crate::theme::{TEXT_INPUT, TEXT_META};
use crate::ui::badge::{BadgeKind, badge};
use crate::ui::form::{FormKey, Stop};
use crate::ui::icon::{self, Icon};
use crate::ui::pick::{PickOption, pick};
use crate::ui::tokens;

/// Columns of the sheet (`.vhead{grid-template-columns:repeat(4,..)}`).
pub(crate) const COLUMNS: u8 = 4;
/// Gap between columns and between rows (`gap:12px 16px`).
pub(crate) const GAP_X: f32 = 16.0;
pub(crate) const GAP_Y: f32 = 12.0;
/// Height of a one-line field and of a read-only value (`.ro{height:32px}`).
pub(crate) const FIELD_HEIGHT: f32 = 32.0;
/// Gap between a label and its field (`.fld{gap:4px}`).
const LABEL_GAP: f32 = 4.0;
/// The least width of one column, so a narrow window still shows something.
const COLUMN_MIN: f32 = 60.0;

/// The id of the master form in the shared form model ([`crate::ui::form`]).
pub(crate) fn form_id() -> Id {
    Id::unique("masters-form")
}

/// The ids of the form's one-line fields, in the order the last frame drew them. A test gives
/// one the keyboard with these.
#[must_use]
pub fn line_ids(ctx: &egui::Context) -> Vec<Id> {
    crate::ui::form::lines(ctx, form_id())
}

/// The id of the party's address, the form's multi-line field.
#[must_use]
pub fn address_id() -> Id {
    Id::unique("masters-form-address")
}

/// Turns Enter in a one-line field into a move to the next field, and Shift+Enter into a move to
/// the previous one. Runs before the fields draw: egui moves the keyboard when the focused field
/// says it wants focus, and forgets the direction at the start of each frame. The fields are the
/// ones the last frame drew; the list is drawn afresh after this.
pub(crate) fn enter_moves_focus(ui: &Ui) -> FormKey {
    crate::ui::form::keys(ui, form_id())
}

/// Adds a one-line field named `label` (its visible caption) and notes its id for
/// [`enter_moves_focus`].
pub(super) fn one_line(ui: &mut Ui, label: &str, edit: egui::TextEdit<'_>) -> egui::Response {
    let id = crate::ui::form::field_id(ui.ctx(), form_id().with(label));
    let response = ui.add(edit.id(id));
    crate::ui::a11y::name(ui, &response, egui::accesskit::Role::TextInput, label);
    crate::ui::a11y::show_focused(&response);
    crate::ui::form::register(ui.ctx(), form_id(), response.id, Stop::Line);
    response
}

/// Draws the result of the GSTIN check under the GSTIN field (index.html:1810): nothing when the
/// field is empty; "Check character OK" with the PAN and state the GSTIN holds when every test
/// passes; the reason in the error ink when one fails.
pub(crate) fn draw_gstin_check(ui: &mut Ui, text: &str) {
    match check_gstin(text) {
        GstinCheck::Empty => {}
        GstinCheck::Valid => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                badge(ui, BadgeKind::Ok, &crate::i18n::t("masters.check_ok"));
                if let Some(hint) = gstin_hint(text) {
                    let t = tokens(ui);
                    ui.label(RichText::new(hint).size(TEXT_META).color(t.text_3));
                }
            });
        }
        GstinCheck::Invalid(reason) => {
            let t = tokens(ui);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (spot, _) = ui.allocate_exact_size(vec2(14.0, 16.0), egui::Sense::hover());
                let glyph = egui::Rect::from_center_size(spot.center(), egui::Vec2::splat(14.0));
                icon::paint(ui.painter(), glyph, Icon::X, t.bad);
                ui.label(RichText::new(reason).size(TEXT_META).color(t.bad));
            });
        }
    }
}

/// What the UIN field says under it: nothing when empty, a badge and the state its first two
/// digits name when the layout passes, the reason in red when it does not.
pub(crate) fn draw_uin_check(ui: &mut Ui, text: &str) {
    match check_uin(text) {
        UinCheck::Empty => {}
        UinCheck::Valid => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                badge(ui, BadgeKind::Ok, &crate::i18n::t("masters.uin_ok"));
                if let Some(hint) = uin_hint(text) {
                    let t = tokens(ui);
                    ui.label(RichText::new(hint).size(TEXT_META).color(t.text_3));
                }
            });
        }
        UinCheck::Invalid(reason) => {
            let t = tokens(ui);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (spot, _) = ui.allocate_exact_size(vec2(14.0, 16.0), egui::Sense::hover());
                let glyph = egui::Rect::from_center_size(spot.center(), egui::Vec2::splat(14.0));
                icon::paint(ui.painter(), glyph, Icon::X, t.bad);
                ui.label(RichText::new(reason).size(TEXT_META).color(t.bad));
            });
        }
    }
}

pub(super) fn registration_label(r: RegistrationType) -> String {
    match r {
        RegistrationType::Regular => crate::i18n::t("masters.reg.regular"),
        RegistrationType::Composition => crate::i18n::t("masters.reg.composition"),
        RegistrationType::Unregistered => crate::i18n::t("masters.reg.unregistered"),
        RegistrationType::Consumer => crate::i18n::t("masters.reg.consumer"),
        RegistrationType::Sez => crate::i18n::t("masters.reg.sez"),
        RegistrationType::Overseas => crate::i18n::t("masters.reg.overseas"),
        RegistrationType::Uin => crate::i18n::t("masters.reg.uin"),
    }
}

pub(super) const REGISTRATIONS: [RegistrationType; 7] = [
    RegistrationType::Regular,
    RegistrationType::Composition,
    RegistrationType::Unregistered,
    RegistrationType::Consumer,
    RegistrationType::Sez,
    RegistrationType::Overseas,
    RegistrationType::Uin,
];

fn nature_label(n: Nature) -> String {
    match n {
        Nature::Asset => crate::i18n::t("masters.nature.asset"),
        Nature::Liability => crate::i18n::t("masters.nature.liability"),
        Nature::Income => crate::i18n::t("masters.nature.income"),
        Nature::Expense => crate::i18n::t("masters.nature.expense"),
    }
}

const NATURES: [Nature; 4] = [
    Nature::Asset,
    Nature::Liability,
    Nature::Income,
    Nature::Expense,
];

fn valuation_label(v: ValuationMethod) -> String {
    match v {
        ValuationMethod::AverageCost => crate::i18n::t("masters.valuation.average_cost"),
        ValuationMethod::Fifo => crate::i18n::t("masters.valuation.fifo"),
        ValuationMethod::LastPurchaseCost => crate::i18n::t("masters.valuation.last_purchase_cost"),
        ValuationMethod::StandardCost => crate::i18n::t("masters.valuation.standard_cost"),
    }
}

const VALUATIONS: [ValuationMethod; 4] = [
    ValuationMethod::AverageCost,
    ValuationMethod::Fifo,
    ValuationMethod::LastPurchaseCost,
    ValuationMethod::StandardCost,
];

fn tax_kind_label(k: TaxLedgerKind) -> String {
    match k {
        TaxLedgerKind::Cgst => "CGST".to_owned(),
        TaxLedgerKind::Sgst => "SGST".to_owned(),
        TaxLedgerKind::Utgst => "UTGST".to_owned(),
        TaxLedgerKind::Igst => "IGST".to_owned(),
        TaxLedgerKind::Cess => "Cess".to_owned(),
        TaxLedgerKind::Tds => "TDS".to_owned(),
        TaxLedgerKind::Tcs => "TCS".to_owned(),
        TaxLedgerKind::Other => crate::i18n::t("masters.tax_kind.other"),
    }
}

const TAX_KINDS: [TaxLedgerKind; 8] = [
    TaxLedgerKind::Cgst,
    TaxLedgerKind::Sgst,
    TaxLedgerKind::Utgst,
    TaxLedgerKind::Igst,
    TaxLedgerKind::Cess,
    TaxLedgerKind::Tds,
    TaxLedgerKind::Tcs,
    TaxLedgerKind::Other,
];

pub(super) fn taxability_label(t: Taxability) -> String {
    match t {
        Taxability::Taxable => crate::i18n::t("masters.taxability.taxable"),
        Taxability::Exempt => crate::i18n::t("masters.taxability.exempt"),
        Taxability::NilRated => crate::i18n::t("masters.taxability.nil_rated"),
        Taxability::NonGst => crate::i18n::t("masters.taxability.non_gst"),
    }
}

pub(super) const TAXABILITIES: [Taxability; 4] = [
    Taxability::Taxable,
    Taxability::Exempt,
    Taxability::NilRated,
    Taxability::NonGst,
];

/// The width of a field `span` columns wide in the sheet `ui` lays out.
pub(super) fn span_width(ui: &Ui, span: u8) -> f32 {
    let gaps = GAP_X * f32::from(COLUMNS - 1);
    let column = ((ui.max_rect().width() - gaps) / f32::from(COLUMNS)).max(COLUMN_MIN);
    column * f32::from(span) + GAP_X * f32::from(span.saturating_sub(1))
}

/// One field (`.fld`): `label` in the label style, then `body`, `span` columns wide.
pub(crate) fn fld(ui: &mut Ui, span: u8, label: &str, body: impl FnOnce(&mut Ui)) {
    let width = span_width(ui, span);
    ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing = vec2(6.0, LABEL_GAP);
        let t = tokens(ui);
        ui.label(RichText::new(label).size(TEXT_META).color(t.text_2));
        body(ui);
    });
}

/// A one-line input as wide as its field, 32 points tall.
pub(crate) fn input(ui: &mut Ui, label: &str, value: &mut String) -> egui::Response {
    one_line(
        ui,
        label,
        egui::TextEdit::singleline(value)
            .font(FontId::proportional(TEXT_INPUT))
            .align(Align2::LEFT_CENTER)
            .min_size(vec2(0.0, FIELD_HEIGHT))
            .desired_width(ui.available_width()),
    )
}

/// A one-line text field.
fn text_row(ui: &mut Ui, span: u8, label: &str, value: &mut String) {
    fld(ui, span, label, |ui| {
        input(ui, label, value);
    });
}

/// A one-line field for a number, right-aligned (`input.num`).
fn number_row(ui: &mut Ui, span: u8, label: &str, value: &mut String) {
    fld(ui, span, label, |ui| {
        one_line(
            ui,
            label,
            egui::TextEdit::singleline(value)
                .font(FontId::proportional(TEXT_INPUT))
                .align(Align2::RIGHT_CENTER)
                .min_size(vec2(0.0, FIELD_HEIGHT))
                .desired_width(ui.available_width()),
        );
    });
}

/// A multi-line text field.
fn area_row(ui: &mut Ui, span: u8, id: Id, label: &str, value: &mut String) {
    fld(ui, span, label, |ui| {
        let response = ui.add(
            egui::TextEdit::multiline(value)
                .id(id)
                .font(FontId::proportional(TEXT_INPUT))
                .desired_rows(3)
                .desired_width(ui.available_width()),
        );
        crate::ui::a11y::name(
            ui,
            &response,
            egui::accesskit::Role::MultilineTextInput,
            label,
        );
    });
}

/// A switch: a check box that names what it switches (UX review F-03: "Maintain bill-wise", not
/// "On"), on the line where a field's label would be, so it lines up with its neighbours.
pub(super) fn switch_row(ui: &mut Ui, span: u8, label: &str, value: &mut bool) {
    fld(ui, span, "", |ui| {
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), FIELD_HEIGHT),
            Layout::left_to_right(Align::Center),
            |ui| {
                let response = crate::ui::form::check_box(ui, form_id(), label, value);
                crate::ui::a11y::name_selected(
                    ui,
                    &response,
                    egui::accesskit::Role::CheckBox,
                    *value,
                    label,
                );
            },
        );
    });
}

/// A value shown, not edited (`.ro`): the text in the input size, 32 points tall.
fn read_only_row(ui: &mut Ui, span: u8, label: &str, text: &str) {
    fld(ui, span, label, |ui| {
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), FIELD_HEIGHT),
            Layout::left_to_right(Align::Center),
            |ui| {
                let t = tokens(ui);
                ui.label(RichText::new(text).size(TEXT_INPUT).color(t.text));
            },
        );
    });
}

/// A note across the sheet, in the hint style.
fn sheet_note(ui: &mut Ui, text: &str) {
    fld(ui, COLUMNS, "", |ui| {
        let t = tokens(ui);
        ui.label(RichText::new(text).size(TEXT_META).color(t.text_3));
    });
}

/// The pick fields of a stock item that take a master of their own (Alt+C makes one there).
pub(crate) const ITEM_UNDER: &str = "i-group";
/// The ledger's Under.
pub(crate) const LEDGER_UNDER: &str = "l-group";
/// The stock item's Unit.
pub(crate) const ITEM_UNIT: &str = "i-unit";

/// Whether the keyboard is on the pick field `salt` names.
pub(crate) fn on_pick(ctx: &egui::Context, salt: &str) -> bool {
    ctx.memory(|m| m.has_focus(Id::unique(("masters-pick", salt))))
}

/// What is typed in the pick field `salt` names and is no option's: the name of the master Alt+C
/// makes from it (round s110).
pub(crate) fn typed_in_pick(ctx: &egui::Context, salt: &str) -> Option<String> {
    crate::ui::pick::typed(ctx, Id::unique(("masters-pick", salt)))
}

/// A pick field over `options` as wide as its field, with a first option that clears the
/// choice ([`crate::ui::pick`]: the type-ahead every list uses).
fn choose_opt<T: Copy + PartialEq>(
    ui: &mut Ui,
    span: u8,
    salt: &str,
    label: &str,
    current: &mut Option<T>,
    none_label: &str,
    options: &[(T, String)],
) {
    let mut offer = vec![PickOption::new(None, none_label)];
    offer.extend(
        options
            .iter()
            .map(|(value, name)| PickOption::new(Some(*value), name.clone())),
    );
    let mut chosen = Some(*current);
    fld(ui, span, label, |ui| {
        let width = ui.available_width();
        pick(
            ui,
            form_id(),
            Id::unique(("masters-pick", salt)),
            label,
            width,
            &mut chosen,
            &offer,
            none_label,
        );
    });
    if let Some(value) = chosen {
        *current = value;
    }
}

/// A pick field over a fixed list of choices, one of which is always chosen.
fn choose_one<T: Copy + PartialEq>(
    ui: &mut Ui,
    span: u8,
    salt: &str,
    label: &str,
    current: &mut T,
    options: &[(T, String)],
) {
    fld(ui, span, label, |ui| {
        let width = ui.available_width();
        choose_one_bare(ui, salt, label, width, current, options);
    });
}

/// [`choose_one`] with no caption over it, `width` wide: a cell of a table of rows.
pub(super) fn choose_one_bare<T: Copy + PartialEq>(
    ui: &mut Ui,
    salt: &str,
    label: &str,
    width: f32,
    current: &mut T,
    options: &[(T, String)],
) {
    let offer: Vec<PickOption<T>> = options
        .iter()
        .map(|(value, name)| PickOption::new(*value, name.clone()))
        .collect();
    let mut chosen = Some(*current);
    pick(
        ui,
        form_id(),
        Id::unique(("masters-pick", salt)),
        label,
        width,
        &mut chosen,
        &offer,
        "",
    );
    if let Some(value) = chosen {
        *current = value;
    }
}

/// What a party's "Pricing level applicable" offers: the engine's `levels` (the names the price
/// lists hold, sorted), then Not Applicable, which is no level.
pub(crate) fn level_offer(levels: &[String]) -> Vec<String> {
    let mut offer = levels.to_vec();
    offer.push(crate::i18n::t("masters.field.level_none"));
    offer
}

/// Whether the party form shows "Pricing level applicable": once a price list names a level, or
/// when the party already has one. A company with no price lists has nothing to offer, and its
/// form stays as before.
fn shows_level(p: &PartyDraft, levels: &[String]) -> bool {
    !levels.is_empty() || !p.price_level.trim().is_empty()
}

/// The party's "Pricing level applicable" (round s25; the set up price list page,
/// <https://help.tallysolutions.com/set-up-price-list/>, read 2026-11-29), picked from the
/// engine's `levels` or Not Applicable (an empty `level`). It takes no typed text: levels match
/// exactly, so a misspelt one would silently give no price. A level no list names any more (from
/// older data) stays shown until another is picked.
fn level_row(ui: &mut Ui, span: u8, level: &mut String, levels: &[String]) {
    let label = crate::i18n::t("masters.field.price_level");
    let none = crate::i18n::t("masters.field.level_none");
    let shown = if level.trim().is_empty() {
        none.clone()
    } else {
        level.clone()
    };
    fld(ui, span, &label, |ui| {
        let combo = egui::ComboBox::from_id_salt("p-level")
            .selected_text(shown)
            .width(ui.available_width())
            .height(FIELD_HEIGHT * 8.0)
            .show_ui(ui, |ui| {
                for name in levels {
                    if ui.selectable_label(level == name, name.as_str()).clicked() {
                        name.clone_into(level);
                    }
                }
                if ui
                    .selectable_label(level.trim().is_empty(), none.as_str())
                    .clicked()
                {
                    level.clear();
                }
            });
        crate::ui::a11y::name(ui, &combo.response, egui::accesskit::Role::ComboBox, &label);
    });
}

/// The party's Country, picked from the e-invoice system's Country Codes master by name
/// (`ledgerly_model::country`), the names in alphabetical order. A country the list does not hold
/// (from older data) stays shown until another is picked; saving it is refused.
fn country_row(ui: &mut Ui, label: &str, country: &mut String) {
    let mut names: Vec<&'static str> = ledgerly_model::country::COUNTRIES
        .iter()
        .map(|(_, name)| *name)
        .collect();
    names.sort_by_cached_key(|n| n.to_lowercase());
    fld(ui, 1, label, |ui| {
        let combo = egui::ComboBox::from_id_salt("p-country")
            .selected_text(country.as_str())
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for name in names {
                    if ui
                        .selectable_label(country.eq_ignore_ascii_case(name), name)
                        .clicked()
                    {
                        name.clone_into(country);
                    }
                }
            });
        crate::ui::a11y::name(ui, &combo.response, egui::accesskit::Role::ComboBox, label);
    });
}

pub(super) fn named<T: Copy>(all: &[T], label: fn(T) -> String) -> Vec<(T, String)> {
    all.iter().map(|v| (*v, label(*v))).collect()
}

/// Sorted `(id, name)` options, skipping `exclude` (the master being altered).
fn sorted_options<T: Copy>(
    items: impl Iterator<Item = (T, u64, String)>,
    exclude: Option<u64>,
) -> Vec<(T, String)> {
    let mut v: Vec<(T, u64, String)> = items.filter(|(_, id, _)| Some(*id) != exclude).collect();
    v.sort_by_cached_key(|(_, id, name)| (name.to_lowercase(), *id));
    v.into_iter().map(|(t, _, name)| (t, name)).collect()
}

/// A switch that adds or drops an optional section of the draft.
fn section_switch<T>(ui: &mut Ui, label: &str, slot: &mut Option<T>, fresh: impl FnOnce() -> T) {
    let mut on = slot.is_some();
    switch_row(ui, 1, label, &mut on);
    if on != slot.is_some() {
        *slot = on.then(fresh);
    }
}

/// Draws the form for `draft` as the sheet. `editing` is the id of the master being altered, so
/// it is left out of the lists of possible parents.
pub(crate) fn draw_form(
    ui: &mut Ui,
    masters: &Masters,
    draft: &mut MasterDraft,
    editing: Option<u64>,
    balance: Option<&str>,
    levels: &[String],
) -> FormKey {
    let key = enter_moves_focus(ui);
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        vec2(width, 0.0),
        Layout::left_to_right(Align::Min).with_main_wrap(true),
        |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(GAP_X, GAP_Y);
            draw_fields(ui, masters, draft, editing, balance, levels);
        },
    );
    key
}

/// The fields of each kind, in sheet order.
fn draw_fields(
    ui: &mut Ui,
    masters: &Masters,
    draft: &mut MasterDraft,
    editing: Option<u64>,
    balance: Option<&str>,
    levels: &[String],
) {
    match draft {
        MasterDraft::Group(d) => draw_group(ui, masters, d, editing),
        MasterDraft::Ledger(d) => draw_ledger(ui, masters, d, balance, levels),
        MasterDraft::Unit(d) => draw_unit(ui, d),
        MasterDraft::StockGroup(d) => {
            text_row(
                ui,
                2,
                &crate::i18n::t("voucher.create_form.name"),
                &mut d.name,
            );
            let options = sorted_options(
                masters
                    .stock_groups
                    .values()
                    .map(|g| (g.id.0, g.id.0, g.name.clone())),
                editing,
            );
            choose_opt(
                ui,
                1,
                "sg-parent",
                &crate::i18n::t("masters.field.under"),
                &mut d.parent,
                &crate::i18n::t("masters.field.primary"),
                &options,
            );
        }
        MasterDraft::Godown(d) => draw_godown(ui, masters, d, editing),
        MasterDraft::CostCategory(d) => text_row(
            ui,
            2,
            &crate::i18n::t("voucher.create_form.name"),
            &mut d.name,
        ),
        MasterDraft::CostCentre(d) => draw_cost_centre(ui, masters, d, editing),
        MasterDraft::VoucherType(d) => draw_voucher_type(ui, masters, d, editing.is_some()),
        MasterDraft::StockItem(d) => draw_stock_item(ui, masters, d, editing.is_some()),
    }
}

/// A voucher type (round s35 alteration, round s36 creation and numbering; mock states
/// `masters.voucher-type-alter`, `-create` and `-manual`). Creating, the name is typed and the
/// type of voucher is chosen, which fills the rest of the form from that type; altering, both are
/// shown. The prefix, suffix, width and restart rows show for Automatic numbering only.
fn draw_voucher_type(ui: &mut Ui, masters: &Masters, d: &mut VoucherTypeDraft, altering: bool) {
    draw_voucher_type_head(ui, masters, d, altering);
    draw_voucher_type_numbering(ui, d);
    switch_row(
        ui,
        2,
        &crate::i18n::t("masters.voucher_type.print_after_save"),
        &mut d.print_after_save,
    );
}

/// Name and type of voucher: shown when altering; typed and chosen when creating, the choice
/// filling the form from the chosen type.
fn draw_voucher_type_head(
    ui: &mut Ui,
    masters: &Masters,
    d: &mut VoucherTypeDraft,
    altering: bool,
) {
    if altering {
        read_only_row(ui, 2, &crate::i18n::t("masters.field.name"), &d.name);
        let kind = d.stored.as_ref().map_or_else(String::new, |t| {
            ledgerly_model::seed_voucher_types::default_voucher_types()
                .into_iter()
                .find(|seed| seed.base == t.base)
                .map_or_default(|seed| seed.name)
        });
        read_only_row(ui, 1, &crate::i18n::t("masters.voucher_type.kind"), &kind);
    } else {
        text_row(ui, 2, &crate::i18n::t("masters.field.name"), &mut d.name);
        let mut types: Vec<(u64, String)> = masters
            .voucher_types
            .values()
            .map(|t| (t.id.0, t.name.clone()))
            .collect();
        types.sort_by_key(|t| t.1.to_lowercase());
        let before = d.stored.as_ref().map(|t| t.id.0);
        let mut chosen = before;
        choose_opt(
            ui,
            1,
            "vt-parent",
            &crate::i18n::t("masters.voucher_type.select_kind"),
            &mut chosen,
            &crate::i18n::t("masters.voucher_type.not_chosen"),
            &types,
        );
        if chosen != before {
            match chosen.and_then(|id| masters.voucher_types.get(&ledgerly_core::VoucherTypeId(id)))
            {
                Some(parent) => d.inherit(parent),
                None => d.stored = None,
            }
        }
    }
}

/// Abbreviation, method of numbering and, for Automatic, the prefix, suffix, width and restart.
fn draw_voucher_type_numbering(ui: &mut Ui, d: &mut VoucherTypeDraft) {
    text_row(
        ui,
        1,
        &crate::i18n::t("masters.voucher_type.abbreviation"),
        &mut d.abbreviation,
    );
    let methods = super::NUMBERING_METHODS.map(|m| (m, crate::i18n::t(method_key(m))));
    choose_one(
        ui,
        2,
        "vt-method",
        &crate::i18n::t("masters.voucher_type.numbering"),
        &mut d.method,
        &methods,
    );
    if d.shows_numbering_details() {
        text_row(
            ui,
            1,
            &crate::i18n::t("masters.voucher_type.prefix"),
            &mut d.prefix,
        );
        text_row(
            ui,
            1,
            &crate::i18n::t("masters.voucher_type.suffix"),
            &mut d.suffix,
        );
        number_row(
            ui,
            1,
            &crate::i18n::t("masters.voucher_type.start"),
            &mut d.start,
        );
        number_row(
            ui,
            1,
            &crate::i18n::t("masters.voucher_type.width"),
            &mut d.width,
        );
        prefill_row(ui, d);
        let restarts = [
            RestartPeriod::Never,
            RestartPeriod::Yearly,
            RestartPeriod::Monthly,
        ]
        .map(|r| (r, crate::i18n::t(restart_key(r))));
        choose_one(
            ui,
            1,
            "vt-restart",
            &crate::i18n::t("masters.voucher_type.restart"),
            &mut d.restart,
            &restarts,
        );
    }
    if d.shows_renumbering() {
        renumber_row(ui, d);
    }
}

/// "Prefill with zero", Yes or No (round s37).
fn prefill_row(ui: &mut Ui, d: &mut VoucherTypeDraft) {
    let prefill = [true, false].map(|on| {
        (
            on,
            crate::i18n::t(if on {
                "masters.voucher_type.prefill_yes"
            } else {
                "masters.voucher_type.prefill_no"
            }),
        )
    });
    choose_one(
        ui,
        1,
        "vt-prefill",
        &crate::i18n::t("masters.voucher_type.prefill"),
        &mut d.prefill_zero,
        &prefill,
    );
}

/// "When a voucher is deleted": Renumber vouchers or Retain original voucher no. (round s37).
fn renumber_row(ui: &mut Ui, d: &mut VoucherTypeDraft) {
    let choices =
        [Renumbering::Renumber, Renumbering::Retain].map(|r| (r, crate::i18n::t(renumber_key(r))));
    choose_one(
        ui,
        2,
        "vt-renumber",
        &crate::i18n::t("masters.voucher_type.renumber"),
        &mut d.renumber,
        &choices,
    );
}

const fn renumber_key(r: Renumbering) -> &'static str {
    match r {
        Renumbering::Renumber => "masters.voucher_type.renumber_yes",
        Renumbering::Retain => "masters.voucher_type.renumber_no",
    }
}

const fn method_key(m: NumberingMethod) -> &'static str {
    match m {
        NumberingMethod::Automatic => "masters.voucher_type.numbering_automatic",
        NumberingMethod::AutomaticManualOverride => "masters.voucher_type.numbering_override",
        NumberingMethod::MultiUserAuto => "masters.voucher_type.numbering_multi_user",
        NumberingMethod::Manual => "masters.voucher_type.numbering_manual",
        NumberingMethod::None => "masters.voucher_type.numbering_none",
    }
}

const fn restart_key(r: RestartPeriod) -> &'static str {
    match r {
        RestartPeriod::Never => "masters.voucher_type.restart_never",
        RestartPeriod::Yearly => "masters.voucher_type.restart_yearly",
        RestartPeriod::Monthly => "masters.voucher_type.restart_monthly",
    }
}

fn draw_godown(ui: &mut Ui, masters: &Masters, d: &mut TreeDraft, editing: Option<u64>) {
    text_row(
        ui,
        2,
        &crate::i18n::t("voucher.create_form.name"),
        &mut d.name,
    );
    let options = sorted_options(
        masters
            .godowns
            .values()
            .map(|g| (g.id.0, g.id.0, g.name.clone())),
        editing,
    );
    choose_opt(
        ui,
        1,
        "gd-parent",
        &crate::i18n::t("masters.field.under"),
        &mut d.parent,
        &crate::i18n::t("masters.field.primary"),
        &options,
    );
}

fn draw_cost_centre(ui: &mut Ui, masters: &Masters, d: &mut CostCentreDraft, editing: Option<u64>) {
    text_row(
        ui,
        2,
        &crate::i18n::t("voucher.create_form.name"),
        &mut d.name,
    );
    let categories = sorted_options(
        masters
            .cost_categories
            .values()
            .map(|c| (c.id, c.id.0, c.name.clone())),
        None,
    );
    choose_opt(
        ui,
        1,
        "cc-category",
        &crate::i18n::t("masters.field.category"),
        &mut d.category,
        &crate::i18n::t("masters.field.choose"),
        &categories,
    );
    let centres = sorted_options(
        masters
            .cost_centres
            .values()
            .map(|c| (c.id, c.id.0, c.name.clone())),
        editing,
    );
    choose_opt(
        ui,
        1,
        "cc-parent",
        &crate::i18n::t("masters.field.under"),
        &mut d.parent,
        &crate::i18n::t("masters.field.primary"),
        &centres,
    );
}

fn draw_group(ui: &mut Ui, masters: &Masters, d: &mut GroupDraft, editing: Option<u64>) {
    text_row(
        ui,
        2,
        &crate::i18n::t("voucher.create_form.name"),
        &mut d.name,
    );
    text_row(
        ui,
        1,
        &crate::i18n::t("masters.field.alias"),
        &mut d.aliases,
    );
    let groups = sorted_options(
        masters
            .groups
            .values()
            .map(|g| (g.id, g.id.0, g.name.clone())),
        editing,
    );
    choose_opt(
        ui,
        1,
        "g-parent",
        &crate::i18n::t("masters.field.under"),
        &mut d.parent,
        &crate::i18n::t("masters.field.primary"),
        &groups,
    );
    ui.end_row();
    if d.parent.is_none() {
        choose_opt(
            ui,
            1,
            "g-nature",
            &crate::i18n::t("masters.field.nature"),
            &mut d.nature,
            &crate::i18n::t("masters.field.choose"),
            &named(&NATURES, nature_label),
        );
        switch_row(
            ui,
            1,
            &crate::i18n::t("masters.field.affects_gross_profit"),
            &mut d.affects_gross_profit,
        );
    } else {
        sheet_note(ui, &crate::i18n::t("masters.field.nature_note"));
    }
}

/// Where the form keeps whether the ledger's "More details" are open.
fn more_key() -> Id {
    Id::unique("masters-ledger-more-details")
}

/// Opens or closes the ledger form's "More details" section. A test that needs a field in it
/// (Alias on a new ledger, Opening balance, the section switches) opens it first.
pub fn set_more_details(ctx: &egui::Context, open: bool) {
    ctx.data_mut(|d| d.insert_temp(more_key(), open));
}

/// True when a field in the "More details" section holds something that could fail the checks
/// or would otherwise be hidden; the section then stays open so the user can see it.
fn more_in_use(d: &LedgerDraft, altering: bool) -> bool {
    let party_rest = d.party.as_ref().is_some_and(|p| {
        !p.pan.trim().is_empty()
            || !p.pincode.trim().is_empty()
            || p.registration != RegistrationType::Regular
            || !p.changes.is_empty()
            || !p.ecommerce_gstin.trim().is_empty()
            || (!altering && !p.price_level.trim().is_empty())
    });
    (!altering && !d.aliases.trim().is_empty())
        || !d.opening.trim().is_empty()
        || d.cost_centres
        || d.bank.is_some()
        || d.tax.is_some()
        || d.gst.is_some()
        || d.terms.in_use()
        || party_rest
}

/// The ledger, as the mock's compact form (index.html:1802-1812): Name, Under and Bill-wise;
/// GSTIN, State and Credit days. An altered ledger (`balance` is its closing balance as the
/// engine gave it) shows the mock's detail layout: Name, Alias, Under; then Bill-wise and Balance.
/// Everything else the master holds sits under "More details".
#[allow(
    clippy::too_many_lines,
    reason = "one drawing pass of the screen, a line for each part of it"
)]
fn draw_ledger(
    ui: &mut Ui,
    masters: &Masters,
    d: &mut LedgerDraft,
    balance: Option<&str>,
    levels: &[String],
) {
    let altering = balance.is_some();
    // Only the predefined Profit & Loss A/c is altered with no group: it sits under Primary.
    let ledger_none_label = if altering && d.group.is_none() {
        "masters.field.primary"
    } else {
        "masters.field.choose"
    };
    text_row(
        ui,
        2,
        &crate::i18n::t("voucher.create_form.name"),
        &mut d.name,
    );
    if altering {
        text_row(
            ui,
            1,
            &crate::i18n::t("masters.field.alias"),
            &mut d.aliases,
        );
    }
    let groups = sorted_options(
        masters
            .groups
            .values()
            .map(|g| (g.id, g.id.0, g.name.clone())),
        None,
    );
    choose_opt(
        ui,
        1,
        LEDGER_UNDER,
        &crate::i18n::t("masters.field.under"),
        &mut d.group,
        &crate::i18n::t(ledger_none_label),
        &groups,
    );
    if !altering {
        switch_row(
            ui,
            1,
            &crate::i18n::t("masters.field.bill_wise"),
            &mut d.bill_wise,
        );
    }
    ui.end_row();
    if let Some(p) = d.party.as_mut() {
        draw_party_head(ui, p);
    } else {
        // The mock always shows the GSTIN line; ours is the party section's, so its switch takes
        // the line's place until it is on (it is then switched off under "More details").
        section_switch(
            ui,
            &crate::i18n::t("masters.field.party_details"),
            &mut d.party,
            PartyDraft::default,
        );
        if d.party.is_some() {
            // The switch is no longer there: its place, and the keyboard, go to the GSTIN.
            crate::ui::form::focus_named(ui.ctx(), form_id().with("GSTIN"));
        }
    }
    if d.bill_wise {
        number_row(
            ui,
            1,
            &crate::i18n::t("masters.field.credit_days"),
            &mut d.credit_days,
        );
    }
    ui.end_row();
    if altering {
        // A party's "Pricing level applicable" takes the two columns under the name (mock
        // `masters.party-price-level`); otherwise a spacer keeps Bill-wise and Balance under them,
        // as the mock's City does.
        match d.party.as_mut() {
            Some(p) if shows_level(p, levels) => level_row(ui, 2, &mut p.price_level, levels),
            Some(_) | None => fld(ui, 2, "", |_| {}),
        }
        switch_row(
            ui,
            1,
            &crate::i18n::t("masters.field.bill_wise"),
            &mut d.bill_wise,
        );
    }
    if let Some(text) = balance {
        read_only_row(ui, 1, &crate::i18n::t("masters.col.balance"), text);
    }
    if altering {
        ui.end_row();
    }
    draw_closing_rows(ui, masters, d);
    // Content in a hidden field opens the section and keeps it open (a latch), so the user always
    // sees what they typed. The toggle row is always drawn so the fields below keep their ids.
    if more_in_use(d, altering) {
        set_more_details(ui.ctx(), true);
    }
    let open = ui
        .ctx()
        .data(|x| x.get_temp::<bool>(more_key()))
        .unwrap_or(false);
    fld(ui, COLUMNS, "", |ui| {
        let t = tokens(ui);
        let text = if open {
            crate::i18n::t("masters.more.fewer")
        } else {
            crate::i18n::t("masters.more.more")
        };
        let r = ui.add(
            egui::Button::new(RichText::new(&text).size(TEXT_META).color(t.accent_ink))
                .frame(false),
        );
        crate::ui::a11y::name(
            ui,
            &r,
            egui::accesskit::Role::Button,
            &crate::i18n::t("masters.more.name"),
        );
        if r.clicked() && !more_in_use(d, altering) {
            set_more_details(ui.ctx(), !open);
        }
    });
    ui.end_row();
    if open {
        draw_ledger_more(ui, d, altering, levels);
        if super::party_terms::is_party(masters, d.group) {
            draw_party_terms(ui, &mut d.terms, d.bill_wise);
        }
    }
}

fn closing_key() -> Id {
    Id::unique("masters-ledger-closing-allowed")
}

/// Tells the ledger form whether the company enters closing stock by hand (it does not value its
/// stock items); the closing stock rows show only then, and only for a ledger under Stock-in-Hand.
pub fn set_closing_allowed(ctx: &egui::Context, allowed: bool) {
    ctx.data_mut(|d| d.insert_temp(closing_key(), allowed));
}

/// The closing stock rows of a ledger under Stock-in-Hand (mock `masters.ledger-closing-stock`;
/// "Stock Items - FAQ", <https://help.tallysolutions.com/stock-items-faq/>, read 2026-12-20: the
/// closing date and amount are entered in the ledger's alteration screen, "different dates and
/// their closing stock values"), then one blank row; typing in the blank row adds it to the
/// draft, clearing both cells of a row removes it when saved. The engine checks the rows.
fn draw_closing_rows(ui: &mut Ui, masters: &Masters, d: &mut LedgerDraft) {
    let allowed = ui
        .ctx()
        .data(|x| x.get_temp::<bool>(closing_key()))
        .unwrap_or(false);
    // Rows already entered stay in view when the ledger is moved or the company starts to value
    // its stock items: the engine then asks for them to be cleared, which needs the rows.
    if d.closing.is_empty() && !(allowed && masters.under_stock_in_hand(d.group)) {
        return;
    }
    let title = crate::i18n::t("masters.field.closing_stock");
    let date_label = crate::i18n::t("masters.field.closing_date");
    let value_label = crate::i18n::t("masters.field.closing_value");
    fld(ui, COLUMNS, "", |ui| {
        let t = tokens(ui);
        ui.label(
            RichText::new(&title)
                .size(TEXT_INPUT)
                .strong()
                .color(t.text),
        );
        ui.label(
            RichText::new(crate::i18n::t("masters.note.closing_stock"))
                .size(TEXT_META)
                .color(t.text_3),
        );
        let width = span_width(ui, 1);
        let mut spare = ClosingRow::default();
        egui::Grid::new("l-closing-rows")
            .num_columns(2)
            .min_col_width(width)
            .spacing(vec2(GAP_X, 6.0))
            .show(ui, |ui| {
                ui.label(RichText::new(&date_label).size(TEXT_META).color(t.text_2));
                ui.label(RichText::new(&value_label).size(TEXT_META).color(t.text_2));
                ui.end_row();
                for row in d.closing.iter_mut().chain(std::iter::once(&mut spare)) {
                    one_line(
                        ui,
                        &date_label,
                        egui::TextEdit::singleline(&mut row.date)
                            .font(FontId::proportional(TEXT_INPUT))
                            .min_size(vec2(0.0, FIELD_HEIGHT))
                            .desired_width(width),
                    );
                    one_line(
                        ui,
                        &value_label,
                        egui::TextEdit::singleline(&mut row.value)
                            .font(FontId::proportional(TEXT_INPUT))
                            .align(Align2::RIGHT_CENTER)
                            .min_size(vec2(0.0, FIELD_HEIGHT))
                            .desired_width(width),
                    );
                    ui.end_row();
                }
            });
        if spare != ClosingRow::default() {
            d.closing.push(spare);
        }
    });
    ui.end_row();
}

/// The credit limit and the MSME details of a party (round s111).
fn draw_party_terms(ui: &mut Ui, d: &mut TermsDraft, bill_wise: bool) {
    use crate::i18n::{t, tf};
    ui.end_row();
    let title = t("ledger.terms.title");
    fld(ui, COLUMNS, "", |ui| {
        let ink = tokens(ui).text;
        ui.label(RichText::new(&title).size(TEXT_INPUT).strong().color(ink));
    });
    ui.end_row();
    if !d.is_open() {
        let text = match &d.stored {
            Stored::Unread(why) => tf("ledger.terms.unread", &[("why", why)]),
            Stored::New | Stored::Reading | Stored::Read(_) => t("ledger.terms.reading"),
        };
        sheet_note(ui, &text);
        ui.end_row();
        return;
    }
    number_row(ui, 1, &t("ledger.terms.limit"), &mut d.limit);
    // A check that is on stays open to be turned off, even when bills are no longer kept.
    if bill_wise || d.check_overdue {
        switch_row(ui, 1, &t("ledger.terms.overdue"), &mut d.check_overdue);
    }
    switch_row(
        ui,
        2,
        &t("ledger.terms.post_dated"),
        &mut d.count_post_dated,
    );
    ui.end_row();
    sheet_note(ui, &t("ledger.terms.limit_note"));
    ui.end_row();
    let m = &mut d.msme;
    text_row(ui, 1, &t("ledger.terms.msme_from"), &mut m.from);
    choose_opt(
        ui,
        1,
        "l-msme-class",
        &t("msme.class"),
        &mut m.class,
        &t("msme.pick.class"),
        &named(&EnterpriseClass::ALL, class_label),
    );
    text_row(ui, 2, &t("msme.udyam"), &mut m.udyam);
    ui.end_row();
    choose_opt(
        ui,
        1,
        "l-msme-trader",
        &t("msme.trader"),
        &mut m.trader,
        &t("msme.trader.open"),
        &[(true, t("msme.yes")), (false, t("msme.no"))],
    );
    number_row(ui, 1, &t("msme.agreed"), &mut m.agreed_days);
    ui.end_row();
    sheet_note(ui, &t("ledger.terms.msme_note"));
    ui.end_row();
}

/// The fields under "More details": alias (on create), opening balance, cost centres and the
/// optional sections.
#[allow(
    clippy::too_many_lines,
    reason = "one drawing pass of the screen, a line for each part of it"
)]
fn draw_ledger_more(ui: &mut Ui, d: &mut LedgerDraft, altering: bool, levels: &[String]) {
    if !altering {
        text_row(
            ui,
            1,
            &crate::i18n::t("masters.field.alias"),
            &mut d.aliases,
        );
        ui.end_row();
    }
    fld(
        ui,
        2,
        &crate::i18n::t("masters.field.opening_balance"),
        |ui| {
            ui.horizontal(|ui| {
                let side_w = 72.0;
                let text_w = (ui.available_width() - side_w - 8.0).max(40.0);
                one_line(
                    ui,
                    &crate::i18n::t("masters.field.opening_balance"),
                    egui::TextEdit::singleline(&mut d.opening)
                        .font(FontId::proportional(TEXT_INPUT))
                        .align(Align2::RIGHT_CENTER)
                        .min_size(vec2(0.0, FIELD_HEIGHT))
                        .desired_width(text_w),
                );
                let sides = [(DrCr::Dr, "Dr"), (DrCr::Cr, "Cr")];
                let shown = if d.opening_side == DrCr::Dr {
                    "Dr"
                } else {
                    "Cr"
                };
                egui::ComboBox::from_id_salt("l-side")
                    .selected_text(shown)
                    .width(side_w)
                    .show_ui(ui, |ui| {
                        for (value, name) in sides {
                            ui.selectable_value(&mut d.opening_side, value, name);
                        }
                    });
            });
        },
    );
    ui.end_row();
    switch_row(
        ui,
        1,
        &crate::i18n::t("masters.kind_plural.cost_centre"),
        &mut d.cost_centres,
    );
    if d.party.is_some() {
        section_switch(
            ui,
            &crate::i18n::t("masters.field.party_details"),
            &mut d.party,
            PartyDraft::default,
        );
    }
    section_switch(
        ui,
        &crate::i18n::t("masters.field.bank_details"),
        &mut d.bank,
        BankDraft::default,
    );
    section_switch(
        ui,
        &crate::i18n::t("masters.field.tax_details"),
        &mut d.tax,
        || TaxDraft {
            kind: TaxLedgerKind::Cgst,
            rate_percent: String::new(),
        },
    );
    ui.end_row();
    let kept = d.itc_kept;
    section_switch(
        ui,
        &crate::i18n::t("masters.field.gst_classification"),
        &mut d.gst,
        || GstDraft {
            hsn: String::new(),
            taxability: Taxability::Taxable,
            rate_percent: String::new(),
            nature: None,
            reverse_charge: false,
            ineligible_itc: kept,
        },
    );
    ui.end_row();
    if let Some(p) = d.party.as_mut() {
        draw_party_rest(ui, p, (!altering).then_some(levels));
    }
    if let Some(b) = d.bank.as_mut() {
        draw_bank(ui, b);
    }
    if let Some(t) = d.tax.as_mut() {
        draw_tax(ui, t);
    }
    if let Some(g) = d.gst.as_mut() {
        draw_gst(ui, g);
    }
}

/// The party fields the mock shows on the ledger's second line: the GSTIN with its check, two
/// columns wide, then the state (index.html:1804).
fn draw_party_head(ui: &mut Ui, p: &mut PartyDraft) {
    // A UIN holder has a UIN where other parties have a GSTIN (round s74): one number field,
    // the one that fits the registration type.
    if p.registration == RegistrationType::Uin {
        let label = crate::i18n::t("masters.field.uin");
        fld(ui, 2, &label, |ui| {
            let r = input(ui, &label, &mut p.uin);
            if matches!(check_uin(&p.uin), UinCheck::Invalid(_)) {
                outline_bad(ui, &r);
            }
            draw_uin_check(ui, &p.uin);
        });
    } else {
        fld(ui, 2, "GSTIN", |ui| {
            let r = input(ui, "GSTIN", &mut p.gstin);
            if matches!(check_gstin(&p.gstin), GstinCheck::Invalid(_)) {
                outline_bad(ui, &r);
            }
            draw_gstin_check(ui, &p.gstin);
        });
    }
    let states: Vec<(StateCode, String)> = StateCode::all()
        .map(|s| (s, format!("{:02} {}", s.get(), s.name())))
        .collect();
    let from_number = state_from_number(p);
    choose_opt(
        ui,
        1,
        "p-state",
        &crate::i18n::t("masters.field.state"),
        &mut p.state,
        &from_number,
        &states,
    );
}

/// Draws the error outline round a field whose check failed.
fn outline_bad(ui: &Ui, r: &egui::Response) {
    let t = crate::ui::tokens(ui);
    ui.painter().rect_stroke(
        r.rect.expand(1.0),
        crate::theme::RADIUS_S,
        egui::Stroke::new(1.5, t.bad),
        egui::StrokeKind::Outside,
    );
}

/// What the State field says when no state is chosen: the state the GSTIN (or, for a UIN holder,
/// the UIN) names, or that it is read from the number.
fn state_from_number(p: &PartyDraft) -> String {
    let (state, named, plain) = if p.registration == RegistrationType::Uin {
        (
            ledgerly_core::Uin::parse(p.uin.trim())
                .ok()
                .and_then(|u| u.state()),
            "masters.state.from_uin_named",
            "masters.field.from_uin",
        )
    } else {
        (
            ledgerly_core::Gstin::parse(p.gstin.trim())
                .ok()
                .and_then(|g| g.state()),
            "masters.state.from_gstin_named",
            "masters.field.from_gstin",
        )
    };
    state.map_or_else(
        || crate::i18n::t(plain),
        |s| {
            crate::i18n::tf(
                named,
                &[("code", &format!("{:02}", s.get())), ("name", s.name())],
            )
        },
    )
}

/// The party fields the mock does not show, on lines of their own.
///
/// `levels` is given on a new ledger, whose "Pricing level applicable" sits next to the address
/// (an altered party shows it on the form's third line).
fn draw_party_rest(ui: &mut Ui, p: &mut PartyDraft, levels: Option<&[String]>) {
    choose_one(
        ui,
        1,
        "p-reg",
        &crate::i18n::t("masters.field.registration"),
        &mut p.registration,
        &named(&REGISTRATIONS, registration_label),
    );
    text_row(ui, 1, "PAN", &mut p.pan);
    text_row(
        ui,
        1,
        &crate::i18n::t("masters.field.pin_code"),
        &mut p.pincode,
    );
    country_row(ui, &crate::i18n::t("masters.field.country"), &mut p.country);
    ui.end_row();
    area_row(
        ui,
        2,
        address_id(),
        &crate::i18n::t("masters.field.address"),
        &mut p.address_lines,
    );
    if let Some(levels) = levels
        && shows_level(p, levels)
    {
        level_row(ui, 2, &mut p.price_level, levels);
    }
    ui.end_row();
    draw_operator_row(ui, p);
    super::party_changes::draw(ui, p);
}

/// The e-commerce operator row of a party (round s99): the GSTIN the party collects tax at source
/// under, blank when it is not an operator. A sale through it names this party.
fn draw_operator_row(ui: &mut Ui, p: &mut PartyDraft) {
    let label = crate::i18n::t("masters.field.ecommerce_gstin");
    fld(ui, 2, &label, |ui| {
        let r = input(ui, &label, &mut p.ecommerce_gstin);
        if matches!(check_gstin(&p.ecommerce_gstin), GstinCheck::Invalid(_)) {
            outline_bad(ui, &r);
        }
        draw_gstin_check(ui, &p.ecommerce_gstin);
    });
    ui.end_row();
    sheet_note(ui, &crate::i18n::t("masters.field.ecommerce_note"));
    ui.end_row();
}

fn draw_bank(ui: &mut Ui, b: &mut BankDraft) {
    text_row(
        ui,
        1,
        &crate::i18n::t("masters.field.account_number"),
        &mut b.account_number,
    );
    text_row(ui, 1, "IFSC", &mut b.ifsc);
    text_row(
        ui,
        1,
        &crate::i18n::t("masters.field.bank_name"),
        &mut b.bank_name,
    );
    text_row(
        ui,
        1,
        &crate::i18n::t("masters.field.branch"),
        &mut b.branch,
    );
    ui.end_row();
}

fn draw_tax(ui: &mut Ui, t: &mut TaxDraft) {
    choose_one(
        ui,
        1,
        "t-kind",
        &crate::i18n::t("masters.field.tax"),
        &mut t.kind,
        &named(&TAX_KINDS, tax_kind_label),
    );
    number_row(
        ui,
        1,
        &crate::i18n::t("masters.field.rate_percent"),
        &mut t.rate_percent,
    );
    ui.end_row();
}

fn draw_gst(ui: &mut Ui, g: &mut GstDraft) {
    text_row(ui, 1, "HSN/SAC", &mut g.hsn);
    choose_one(
        ui,
        1,
        "g-tax",
        &crate::i18n::t("masters.field.taxability"),
        &mut g.taxability,
        &named(&TAXABILITIES, taxability_label),
    );
    number_row(
        ui,
        1,
        &crate::i18n::t("masters.field.rate_percent"),
        &mut g.rate_percent,
    );
    ui.end_row();
    choose_one(
        ui,
        2,
        "g-nature",
        &crate::i18n::lit("Nature of transaction"),
        &mut g.nature,
        &named(&TRANSACTION_NATURES, transaction_nature_label),
    );
    switch_row(
        ui,
        1,
        &crate::i18n::lit("Applicable for Reverse Charge"),
        &mut g.reverse_charge,
    );
    ui.end_row();
    choose_one(
        ui,
        2,
        "g-itc",
        &crate::i18n::t("masters.field.ineligible_itc"),
        &mut g.ineligible_itc,
        &named(&ITC_SETTINGS, itc_setting_label),
    );
    ui.end_row();
}

/// The answers of "Is ineligible for input credit?": left to the groups and company, yes, no.
const ITC_SETTINGS: [Option<bool>; 3] = [None, Some(true), Some(false)];

/// The words for one answer of "Is ineligible for input credit?".
fn itc_setting_label(v: Option<bool>) -> String {
    crate::i18n::t(match v {
        None => "masters.itc.follow",
        Some(true) => "masters.itc.yes",
        Some(false) => "masters.itc.no",
    })
}

/// The nature of transaction of a sales ledger, with the accounting product's labels
/// (`NatureOfTransaction`'s sources).
fn transaction_nature_label(n: Option<NatureOfTransaction>) -> String {
    crate::i18n::lit(match n {
        None => "Not set",
        Some(NatureOfTransaction::SystemInferred) => "System Inferred",
        Some(NatureOfTransaction::ExportsTaxable) => "Exports Taxable",
        Some(NatureOfTransaction::ExportsLutBond) => "Exports – LUT/Bond",
        Some(NatureOfTransaction::SalesToSezTaxable) => "Sales to SEZ – Taxable",
        Some(NatureOfTransaction::SalesToSezLutBond) => "Sales to SEZ – LUT/Bond",
        Some(NatureOfTransaction::DeemedExportsTaxable) => "Deemed Exports Taxable",
        Some(NatureOfTransaction::IntrastateDeemedExportsTaxable) => {
            "Intrastate Deemed Exports Taxable"
        }
    })
}

const TRANSACTION_NATURES: [Option<NatureOfTransaction>; 8] = [
    None,
    Some(NatureOfTransaction::SystemInferred),
    Some(NatureOfTransaction::ExportsTaxable),
    Some(NatureOfTransaction::ExportsLutBond),
    Some(NatureOfTransaction::SalesToSezTaxable),
    Some(NatureOfTransaction::SalesToSezLutBond),
    Some(NatureOfTransaction::DeemedExportsTaxable),
    Some(NatureOfTransaction::IntrastateDeemedExportsTaxable),
];

fn draw_unit(ui: &mut Ui, d: &mut UnitDraft) {
    text_row(
        ui,
        1,
        &crate::i18n::t("masters.field.symbol"),
        &mut d.symbol,
    );
    text_row(
        ui,
        2,
        &crate::i18n::t("masters.field.formal_name"),
        &mut d.formal_name,
    );
    number_row(
        ui,
        1,
        &crate::i18n::t("masters.field.decimal_places"),
        &mut d.decimals,
    );
    ui.end_row();
    text_row(ui, 1, &crate::i18n::t("masters.field.uqc"), &mut d.uqc);
}

/// The stock item form's fields.
///
/// `altering` adds the Standard Selling Price rows (a new item is saved first, then given its
/// rates; mock `masters.item-standard-price`).
fn draw_stock_item(ui: &mut Ui, masters: &Masters, d: &mut StockItemDraft, altering: bool) {
    text_row(
        ui,
        2,
        &crate::i18n::t("voucher.create_form.name"),
        &mut d.name,
    );
    text_row(
        ui,
        1,
        &crate::i18n::t("masters.field.alias"),
        &mut d.aliases,
    );
    let groups = sorted_options(
        masters
            .stock_groups
            .values()
            .map(|g| (g.id, g.id.0, g.name.clone())),
        None,
    );
    choose_opt(
        ui,
        1,
        ITEM_UNDER,
        &crate::i18n::t("masters.field.under"),
        &mut d.group,
        &crate::i18n::t("masters.field.none"),
        &groups,
    );
    ui.end_row();
    let units = sorted_options(
        masters
            .units
            .values()
            .map(|u| (u.id, u.id.0, u.symbol.clone())),
        None,
    );
    choose_opt(
        ui,
        1,
        ITEM_UNIT,
        &crate::i18n::t("invoice.col.unit"),
        &mut d.unit,
        &crate::i18n::t("masters.field.choose"),
        &units,
    );
    choose_one(
        ui,
        1,
        "i-valuation",
        &crate::i18n::t("masters.field.valuation"),
        &mut d.valuation,
        &named(&VALUATIONS, valuation_label),
    );
    text_row(ui, 1, "HSN/SAC", &mut d.hsn);
    switch_row(
        ui,
        1,
        &crate::i18n::t("masters.field.track_batches"),
        &mut d.batches,
    );
    if d.batches {
        draw_batch_switches(ui, d);
    }
    draw_item_tax_rows(ui, d);
    super::item_gst::draw(ui, d);
    if altering {
        let unit = d
            .unit
            .and_then(|u| masters.units.get(&u))
            .map_or_default(|u| u.symbol.clone());
        draw_rate_rows(ui, &unit, &mut d.standard_costs, RateRows::Cost);
        draw_rate_rows(ui, &unit, &mut d.standard_prices, RateRows::Selling);
    }
}

/// What an item asks about tax on its purchases: reverse charge, and whether input credit is
/// not available.
fn draw_item_tax_rows(ui: &mut Ui, d: &mut StockItemDraft) {
    switch_row(
        ui,
        1,
        &crate::i18n::lit("Applicable for Reverse Charge"),
        &mut d.reverse_charge,
    );
    ui.end_row();
    choose_one(
        ui,
        2,
        "i-itc",
        &crate::i18n::t("masters.field.ineligible_itc"),
        &mut d.ineligible_itc,
        &named(&ITC_SETTINGS, itc_setting_label),
    );
    ui.end_row();
}

/// What an item kept in batches asks: whether to track the date of manufacturing and to use
/// expiry dates.
fn draw_batch_switches(ui: &mut Ui, d: &mut StockItemDraft) {
    switch_row(
        ui,
        1,
        &crate::i18n::lit("Track date of manufacturing"),
        &mut d.mfg_date,
    );
    switch_row(
        ui,
        1,
        &crate::i18n::lit("Use expiry dates"),
        &mut d.expiry_dates,
    );
}

/// Which dated rates a block of rows edits.
#[derive(Debug, Clone, Copy)]
enum RateRows {
    /// The Standard Cost rows.
    Cost,
    /// The Standard Selling Price rows.
    Selling,
}

/// The Standard Cost or Standard Selling Price rows (mock `masters.item-standard-price`; the set
/// up standard selling price page, <https://help.tallysolutions.com/set-up-standard-selling-price/>,
/// read 2026-11-29: the Standard Rates of an altered item, Standard Cost and Standard Selling
/// Price, each with Applicable From and the rate per `unit`), then one blank row; typing in the
/// blank row adds it to the draft. The rates are kept as typed; the engine checks them when saved.
fn draw_rate_rows(ui: &mut Ui, unit: &str, rows: &mut Vec<StandardPriceRow>, which: RateRows) {
    let (title_key, note_key, grid) = match which {
        RateRows::Cost => (
            "masters.field.standard_cost",
            "masters.note.standard_cost",
            "i-std-costs",
        ),
        RateRows::Selling => (
            "masters.field.standard_price",
            "masters.note.standard_price",
            "i-std-prices",
        ),
    };
    let title = crate::i18n::t(title_key);
    let from_label = crate::i18n::t("masters.field.applicable_from");
    let rate_label = crate::i18n::tf("masters.field.rate_per", &[("unit", unit)]);
    fld(ui, COLUMNS, "", |ui| {
        let t = tokens(ui);
        ui.label(
            RichText::new(&title)
                .size(TEXT_INPUT)
                .strong()
                .color(t.text),
        );
        ui.label(
            RichText::new(crate::i18n::t(note_key))
                .size(TEXT_META)
                .color(t.text_3),
        );
        let width = span_width(ui, 1);
        let mut spare = StandardPriceRow::default();
        egui::Grid::new(grid)
            .num_columns(2)
            .min_col_width(width)
            .spacing(vec2(GAP_X, 6.0))
            .show(ui, |ui| {
                ui.label(RichText::new(&from_label).size(TEXT_META).color(t.text_2));
                ui.label(RichText::new(&rate_label).size(TEXT_META).color(t.text_2));
                ui.end_row();
                for row in rows.iter_mut().chain(std::iter::once(&mut spare)) {
                    one_line(
                        ui,
                        &from_label,
                        egui::TextEdit::singleline(&mut row.from)
                            .font(FontId::proportional(TEXT_INPUT))
                            .min_size(vec2(0.0, FIELD_HEIGHT))
                            .desired_width(width),
                    );
                    one_line(
                        ui,
                        &rate_label,
                        egui::TextEdit::singleline(&mut row.rate)
                            .font(FontId::proportional(TEXT_INPUT))
                            .align(Align2::RIGHT_CENTER)
                            .min_size(vec2(0.0, FIELD_HEIGHT))
                            .desired_width(width),
                    );
                    ui.end_row();
                }
            });
        if spare != StandardPriceRow::default() {
            rows.push(spare);
        }
    });
    ui.end_row();
}
