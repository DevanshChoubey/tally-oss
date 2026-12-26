//! Drawing the screen with egui. Draws and reports events; it computes nothing.
//!
//! The layout follows the mock (`design/mock-v2/index.html`, `sales-invoice`): a page head with
//! the save action, then one voucher sheet (see [`crate::screens::voucher_sheet`]) holding the lock
//! bar when the date is locked, the head (date, party, place of supply, party GSTIN, sales ledger,
//! reference), the line table, and the foot with the narration on the left and the engine's tax
//! box on the right. The type-ahead list floats under its field. Every amount shown is one the
//! engine returned (rule C4). The quantity, rate, discount and typed amount are the user's own
//! input, shown as typed.

use super::compute;
use super::draft::{line_amount, particular_side};
use super::export::{ExportField, ZeroRatedParty, export_fields};
use super::extras::BalanceShown;
use super::keys::{Prompt, read_keys};
use super::with_engine_lines;
use super::{
    DeliveryPart, EInvoiceState, Field, GstBlock, GstResult, GstStatus, InvoiceKind, InvoiceMode,
    ItemInvoiceScreen, Notice, UiEvent, place_label,
};
use crate::i18n::Tr;
use crate::screen::KeyHint;
use crate::screens::entry_print::PrintKey;
use crate::screens::save_gate::Gate;
use crate::screens::voucher_entry::{format_entry_date, parse_entry_date};
use crate::screens::voucher_sheet::{self as sheet, Col, InputSpec, Look, Total};
use crate::shell::submit::{self, CommandReply};
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::a11y;
use crate::ui::badge::{BadgeKind, badge, badge_in_room, badge_with_icon};
use crate::ui::button::{ButtonKind, button};
use crate::ui::icon::Icon;
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head_numbered;
use crate::ui::prov::{ProvKind, prov};
use crate::ui::{format, para_text, tokens};
use crate::worker::Poll;
use crate::{AppCtx, Screen, ScreenAction};
use egui::{Frame, Id, Margin, Rect, Response, RichText, Ui};
use ledgerly_api::{Command, is_gst_tax_ledger};
use ledgerly_core::format::amount_in_words;
use ledgerly_core::{DrCr, LedgerId, Outcome, StateCode};
use ledgerly_model::{Masters, PartyDetails, RegistrationType, Voucher};

/// The one-line purpose under the page title of an item invoice (index.html:1282). The screen asks
/// the engine again after every edit that changes the invoice.
const SUBTITLE: &str = "Item invoice · GST is worked out as you type";

/// The purchase screen's line (index.html:1966, `SCREENS.purchase`): the form is typed by hand.
const PURCHASE_SUBTITLE: &str =
    "Typed by hand \u{b7} no bill reader \u{b7} GST is worked out as you type";

/// The credit note's line (index.html:2006, `noteScreen`); CGST Act s.34(1).
const CREDIT_NOTE_SUBTITLE: &str =
    "Credit note, CGST Act s.34(1): reduces the tax on an invoice already issued";

/// The debit note's line (index.html:2006): the mock names its sample company here; this says
/// "you" because the screen has no company name to hand.
const DEBIT_NOTE_SUBTITLE: &str = "Debit note, purchase return: reduces what you owe the supplier";

/// The line under a purchase's narration (index.html:2005).
const PURCHASE_META: &str =
    "Each line is checked when you leave it. Save waits until every line is complete.";

/// The one-line purpose under the page title of an accounting invoice.
const AS_VOUCHER_SUBTITLE: &str =
    "As voucher mode \u{b7} ledger lines \u{b7} GST is worked out as you type";
const ACCOUNTING_SUBTITLE: &str =
    "Accounting invoice · ledgers under Particulars; GST is worked out as you type";

/// The subtitles of a company without GST (round s27, index.html `sales-invoice.no-gst` and
/// `purchase.no-gst`): the same, with no word of tax.
const PLAIN_SUBTITLE: &str = "Item invoice";
const PLAIN_PURCHASE_SUBTITLE: &str = "Typed by hand \u{b7} no bill reader";
/// [`AS_VOUCHER_SUBTITLE`] for a company without GST: no tax to recompute (round s27).
const PLAIN_AS_VOUCHER_SUBTITLE: &str = "As voucher mode \u{b7} ledger lines";
const PLAIN_ACCOUNTING_SUBTITLE: &str = "Accounting invoice · ledgers under Particulars";

/// The widest item table: heading, width and whether the column holds figures. The mock's
/// columns run # Item HSN Qty Unit Rate GST Amount (index.html:1283); a purchase, credit note and
/// debit note have no Unit (index.html:1999, 2020); a company without GST has no HSN or GST
/// (index.html, `sales-invoice.no-gst`). The discount and typed-amount columns Alt+D brings in sit
/// between Rate and GST; they are live inputs the mock has no column for, so they are hidden until
/// asked for. The last one, the billed quantity (round s111), is drawn after the quantity, whose
/// heading is then Actual. `draw_lines` draws the columns that apply.
const LINE_COLS_DISCOUNT: [Col; 11] = [
    Col::text("#", 36.0),
    Col::rest("Item"),
    Col::text("HSN", 70.0),
    Col::num("Qty", 90.0),
    Col::text("Unit", 60.0),
    Col::num("Rate", 120.0),
    Col::num("Disc %", 64.0),
    Col::num("Typed amount", 108.0),
    Col::num("GST", 60.0),
    Col::num("Amount", 140.0),
    Col::num("Billed", 90.0),
];

/// The billed quantity in [`LINE_COLS_DISCOUNT`].
const BILLED_COL: usize = 10;
/// The quantity's heading beside the billed one.
const ACTUAL_COL: Col = Col::num("Actual", 90.0);

/// The width the narration's caption and its hint need on one line.
const NARRATION_HINT_W: f32 = 370.0;

/// Where an as-voucher row comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowAt {
    /// The party: the input on line 1.
    Party,
    /// Typed particular `n` (a blank entry row included).
    Typed(usize),
    /// A line only the engine adds: the invoice round-off.
    Engine,
}

/// One line of an as-voucher entry as the table lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoucherRow {
    /// The ledger's name.
    pub ledger: String,
    /// `Dr` or `Cr`.
    pub side: &'static str,
    /// The amount with Indian grouping; empty until the engine has answered for a figure it owns.
    pub amount: String,
}

/// The particulars table of an accounting invoice.
const PARTICULAR_COLS: [Col; 4] = [
    Col::text("#", 36.0),
    Col::rest("Particulars"),
    Col::num("Amount", 140.0),
    Col::num("GST", 60.0),
];

/// The lines table of an as-voucher entry: the side column the entry mode is named for.
const VOUCHER_COLS: [Col; 4] = [
    Col::text("#", 36.0),
    Col::rest("Ledger"),
    Col::text("Dr / Cr", 70.0),
    Col::num("Amount", 170.0),
];

/// Where a text field sits in the focus order and what it says when empty.
struct FieldSpec {
    id: Id,
    field: Field,
    /// The name a screen reader gives the field: its caption, or the column heading.
    name: &'static str,
    hint: &'static str,
}

/// How a field looks: the sheet's input look, whether it holds figures, whether it is flagged.
#[derive(Clone, Copy)]
struct Style {
    look: Look,
    numeric: bool,
    invalid: bool,
}

/// A box in the head.
const BOXED: Style = Style {
    look: Look::Boxed,
    numeric: false,
    invalid: false,
};

/// A box in the head that holds figures.
const BOXED_NUM: Style = Style {
    look: Look::Boxed,
    numeric: true,
    invalid: false,
};

/// A text cell of the line table.
const CELL: Style = Style {
    look: Look::Cell,
    numeric: false,
    invalid: false,
};

/// A cell of the line table that holds figures.
const CELL_NUM: Style = Style {
    look: Look::Cell,
    numeric: true,
    invalid: false,
};

/// What every field of a frame reports to: the field the keyboard is wanted on, the field it is on,
/// the events, and where the type-ahead list for the focused field hangs.
struct Cx<'a> {
    want: Option<Field>,
    focus: Field,
    events: &'a mut Vec<UiEvent>,
    anchor: &'a mut Option<Rect>,
}

/// The button pressed this frame, reported after the widgets are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Click {
    /// Save, or Yes on the save question: both ask the engine to save.
    Save,
    /// No on the save question.
    Cancel,
    /// Open the mode list (Ctrl+H).
    ChangeMode,
    /// Open or close the More details panel (Ctrl+I).
    More,
    /// Read a bill photo into a purchase (Ctrl+Alt+O): opens the bill screen.
    BillPhoto,
}

/// One line of the table as the screen shows it. Every figure is the engine's, or empty until
/// the engine has answered for this exact invoice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineShown {
    /// The line's number, counted from 1 over all rows.
    pub number: usize,
    /// The item's HSN code from the masters, or empty when no item is picked.
    pub hsn: String,
    /// The item's unit symbol from the masters, or empty when no item is picked.
    pub unit: String,
    /// The GST rate the engine applied, such as `18%`; empty until the engine has answered.
    pub gst: String,
    /// The taxable value the engine gave the line, with Indian grouping; empty until it answers.
    pub amount: String,
    /// Why the line cannot be worked out yet, for a row that has something typed in it.
    pub problem: Option<String>,
    /// Whether the keyboard is on a cell of this line.
    pub focused: bool,
}

/// The row a field belongs to, for the field kinds that live in the line table.
/// The id, caption and hint of an export field.
fn export_spec(field: ExportField) -> (&'static str, &'static str, &'static str) {
    match field {
        ExportField::ShippingBillNo => ("ship-bill", "Shipping bill no.", ""),
        ExportField::ShippingBillDate => ("ship-date", "Shipping bill date", "dd-mm-yyyy"),
        ExportField::PortCode => ("port", "Port code", ""),
        ExportField::ServicePlace => ("service-place", "Service place of supply", ""),
    }
}

fn row_of(field: Field) -> Option<usize> {
    match field {
        Field::Item(i)
        | Field::Qty(i)
        | Field::Billed(i)
        | Field::Rate(i)
        | Field::Discount(i)
        | Field::Amount(i) => Some(i),
        Field::Date
        | Field::Number
        | Field::ReceivedIn
        | Field::Party
        | Field::Place
        | Field::Account
        | Field::Reference
        | Field::ReferenceDate
        | Field::SupplyDate
        | Field::Accepted
        | Field::DeliveryAddress
        | Field::DeliveryState
        | Field::Delivery(_)
        | Field::Ledger(_)
        | Field::LedgerAmount(_)
        | Field::BillKind(_)
        | Field::BillName(_)
        | Field::BillAmount(_)
        | Field::Export(_)
        | Field::Narration => None,
    }
}

/// The rows of the tax box above the invoice total, in display order, as (label, amount): the
/// engine's taxable value, each tax head at each rate it returned ("CGST 9% on 1,30,085.00", then
/// "SGST 9%"), or the head totals when the engine gave no per-rate rows, and the round-off.
/// Nothing is added here.
#[must_use]
pub fn tax_rows(block: &GstBlock, tr: &Tr) -> Vec<(String, String)> {
    tax_rows_for(block, InvoiceKind::Sales, tr)
}

/// [`tax_rows`] as the mock draws them for `kind`. A purchase and a note write each head with its
/// rate alone ("IGST 18%", index.html:2008); a note leaves out a round-off of nothing
/// (index.html:2037 has no such row), and a round-off that is not nothing is always shown.
#[must_use]
pub(super) fn tax_rows_for(block: &GstBlock, kind: InvoiceKind, tr: &Tr) -> Vec<(String, String)> {
    // The invoice of a company without GST has no taxable value, tax or round-off: only its total.
    if block.stored.is_none() {
        return Vec::new();
    }
    let plain_heads = match kind {
        InvoiceKind::Sales => false,
        InvoiceKind::Purchase | InvoiceKind::CreditNote | InvoiceKind::DebitNote => true,
    };
    let mut rows = vec![(
        tr.t("invoice.taxable_value"),
        format::amount(block.taxable_total),
    )];
    if block.rate_rows.is_empty() {
        for head in &block.heads {
            rows.push((head.head.clone(), format::amount(head.amount)));
        }
    } else {
        let mut previous = None;
        for row in &block.rate_rows {
            let rate = row.rate_percent.normalize();
            let label = if previous == Some(rate) || plain_heads {
                format!("{} {rate}%", row.head)
            } else {
                tr.tf(
                    "invoice.tax_rate_on",
                    &[
                        ("head", &row.head),
                        ("rate", &rate.to_string()),
                        ("taxable", &format::amount(row.taxable)),
                    ],
                )
            };
            previous = Some(rate);
            rows.push((label, format::amount(row.amount)));
        }
    }
    let leave_out = match kind {
        InvoiceKind::Sales | InvoiceKind::Purchase => false,
        InvoiceKind::CreditNote | InvoiceKind::DebitNote => block.round_off.is_zero(),
    };
    if !leave_out {
        rows.push((tr.lit("Round off"), format::amount(block.round_off)));
    }
    rows
}

/// A note with a small "i" in a ring and a bold run, as the mock's place-of-supply note
/// (`.note` with an info icon, index.html:1373).
fn info_note(ui: &mut Ui, lead: &str, bold: &str, rest: &str) {
    let t = tokens(ui);
    let width = ui.available_width();
    Frame::new()
        .fill(t.surface_2)
        .stroke(egui::Stroke::new(
            crate::theme::border_width(crate::ui::kind(ui)),
            t.border,
        ))
        .corner_radius(crate::theme::RADIUS_S)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(width - 24.0 - 2.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (slot, _) =
                    ui.allocate_exact_size(egui::vec2(16.0, 18.0), egui::Sense::hover());
                let c = egui::pos2(slot.center().x, slot.top() + 9.0);
                ui.painter()
                    .circle_stroke(c, 7.0, egui::Stroke::new(1.3, t.text_2));
                ui.painter().text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    "i",
                    egui::FontId::proportional(10.0),
                    t.text_2,
                );
                let mut job = egui::text::LayoutJob::default();
                let line = crate::ui::line_height(crate::theme::TEXT_META);
                let plain = |color| egui::TextFormat {
                    font_id: egui::FontId::proportional(crate::theme::TEXT_META),
                    color,
                    line_height: Some(line),
                    ..egui::TextFormat::default()
                };
                job.append(lead, 0.0, plain(t.text_2));
                job.append(
                    bold,
                    0.0,
                    egui::TextFormat {
                        font_id: crate::ui::bold_font(ui, crate::theme::TEXT_META),
                        color: t.text,
                        line_height: Some(line),
                        ..egui::TextFormat::default()
                    },
                );
                job.append(rest, 0.0, plain(t.text_2));
                ui.add(egui::Label::new(job).wrap());
            });
        });
}

/// "₹1,93,500.00 Dr" for a balance the engine gave.
fn balance_text(b: ledgerly_api::LedgerClosing) -> String {
    let b = match b {
        // The engine's nil balance (TallyPrime's "Nil"), never an assumed zero.
        ledgerly_api::LedgerClosing::Nil => return crate::i18n::t("invoice.balance_nil"),
        ledgerly_api::LedgerClosing::Balance(b) => b,
    };
    let side = match b.side {
        ledgerly_core::DrCr::Dr => "Dr",
        ledgerly_core::DrCr::Cr => "Cr",
    };
    format!("\u{20b9}{} {side}", format::amount(b.amount))
}

/// A text field: reports focus, typing and Enter as events, and notes where it sits so the list
/// can hang under it.
fn text_field(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    spec: &FieldSpec,
    text: &mut String,
    style: Style,
) -> Response {
    if spec.field == Field::Place {
        sheet::select_when_reached(ui, spec.id, text);
    }
    let response = sheet::input(
        ui,
        text,
        &InputSpec {
            id: spec.id,
            hint: spec.hint,
            look: style.look,
            numeric: style.numeric,
            invalid: style.invalid,
            bad_ink: false,
            width: None,
        },
    );
    a11y::name(
        ui,
        &response,
        egui::Role::TextInput,
        &crate::i18n::lit(spec.name),
    );
    if cx.want == Some(spec.field) {
        response.request_focus();
    }
    if response.has_focus() {
        cx.events.push(UiEvent::Focus(spec.field));
    }
    if cx.focus == spec.field {
        *cx.anchor = Some(response.rect);
    }
    if response.changed() {
        cx.events.push(UiEvent::Typed(spec.field));
    }
    if response.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
        let back = ui.ctx().input(|i| i.modifiers.shift);
        cx.events.push(UiEvent::Submit {
            field: spec.field,
            back,
        });
    }
    response
}

/// How far the plain date's text starts from the left edge of its field.
const DATE_TEXT_INSET: f32 = 10.0;

/// A text field that shows `shown` in place of its text while the keyboard is not on it (the mock
/// shows `21 Nov 2026` and `3,850.00`; typing still works on the raw text). With no `shown`, or
/// while the field has the keyboard, it is [`text_field`].
fn text_field_shown(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    spec: &FieldSpec,
    text: &mut String,
    style: Style,
    shown: Option<String>,
) -> Response {
    match shown {
        Some(mut copy) if cx.focus != spec.field => text_field(ui, cx, spec, &mut copy, style),
        Some(_) | None => text_field(ui, cx, spec, text, style),
    }
}

/// The party as the mock's read-only value (index.html:1993): the name, then "· GSTIN" and the
/// check badge, until the keyboard is on the field, when it is the box. An unregistered party
/// shows the name alone, as does any party of a company without GST (`gst` false).
fn party_inline(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    spec: &FieldSpec,
    text: &mut String,
    details: Option<&PartyDetails>,
    party: Option<LedgerId>,
    gst: bool,
) {
    let Some(_) = party.filter(|_| cx.focus != spec.field) else {
        text_field(ui, cx, spec, text, BOXED);
        return;
    };
    let t = tokens(ui);
    // A company without GST shows no GSTIN beside the party (round s27).
    let gstin = details
        .filter(|_| gst)
        .and_then(|p| p.gstin.as_ref())
        .map(|g| g.as_str().to_owned());
    // A UIN holder shows its UIN in the GSTIN's place, with no check badge: only the layout is
    // checked, not its last character (round s74).
    let uin = details
        .filter(|_| gst)
        .and_then(|p| p.uin.as_ref())
        .map(|u| u.as_str().to_owned());
    let name_width = ui
        .painter()
        .layout_no_wrap(
            text.clone(),
            egui::FontId::proportional(crate::theme::TEXT_INPUT),
            t.text,
        )
        .size()
        .x;
    sheet::read_only(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let mut copy = text.clone();
        // The GSTIN is never cut: where the box is narrow the badge goes (the GSTIN is one only
        // because its check character is right), then the name is clipped (round s110).
        let wide = |text: String| {
            let font = egui::FontId::proportional(TEXT_BODY);
            ui.painter().layout_no_wrap(text, font, t.text).size().x + 12.0
        };
        let number = gstin.as_ref().map_or(0.0, |g| wide(format!("\u{b7} {g}")));
        let check = crate::i18n::t("masters.check_ok");
        let left = ui.available_width() - number;
        let badge_fits =
            gstin.is_some() && left - (wide(check.clone()) + 32.0) >= name_width + 20.0;
        let room = if gstin.is_some() {
            (name_width + 20.0).min(left).max(60.0)
        } else {
            (name_width + 20.0).min(ui.available_width())
        };
        let inline = FieldSpec {
            id: spec.id,
            field: spec.field,
            name: spec.name,
            hint: spec.hint,
        };
        inline_cell(ui, cx, &inline, &mut copy, room);
        if let Some(gstin) = gstin {
            let number = ui.label(para_text(&format!("\u{b7} {gstin}"), TEXT_BODY, t.text_2));
            // A `Gstin` exists only after `Gstin::parse`, which checks the check character.
            if badge_fits {
                badge(ui, BadgeKind::Ok, &check);
            } else {
                say_check(ui, number, &gstin, &check);
            }
        }
        if let Some(uin) = uin {
            let text = crate::i18n::tf("invoice.uin_line", &[("uin", &uin)]);
            ui.label(para_text(&format!("\u{b7} {text}"), TEXT_BODY, t.text_2));
        }
    });
}

/// A bare field `width` wide, for [`party_inline`].
fn inline_cell(ui: &mut Ui, cx: &mut Cx<'_>, spec: &FieldSpec, text: &mut String, width: f32) {
    let response = sheet::input(
        ui,
        text,
        &InputSpec {
            id: spec.id,
            hint: spec.hint,
            look: Look::Cell,
            numeric: false,
            invalid: false,
            bad_ink: false,
            width: Some(width),
        },
    );
    a11y::name(
        ui,
        &response,
        egui::Role::TextInput,
        &crate::i18n::lit(spec.name),
    );
    if cx.want == Some(spec.field) {
        response.request_focus();
    }
    if response.has_focus() {
        cx.events.push(UiEvent::Focus(spec.field));
    }
}

/// A cell of plain text in the line table, in the secondary ink unless `strong`.
fn cell_text(ui: &mut Ui, text: &str, strong: bool) {
    let t = tokens(ui);
    let ink = if strong { t.text } else { t.text_2 };
    ui.label(para_text(text, TEXT_BODY, ink));
}

/// Tells the check of a GSTIN whose badge has no room: the pointer on the number shows it, and a
/// screen reader reads it after the number.
fn say_check(ui: &Ui, number: egui::Response, gstin: &str, check: &str) {
    let number = number.on_hover_text(check);
    crate::ui::a11y::name(
        ui,
        &number,
        egui::Role::Label,
        &crate::ui::a11y::join(&[gstin, check]),
    );
}

/// The party's GSTIN with its check badge, the B2C words for an unregistered party, or that its
/// registration is not set.
fn gstin_line(
    ui: &mut Ui,
    masters: &Masters,
    party: Option<LedgerId>,
    details: Option<&PartyDetails>,
) {
    let tr = &crate::i18n::current();
    let t = tokens(ui);
    let Some(party) = party else {
        ui.label(
            RichText::new(tr.t("invoice.choose_party"))
                .size(TEXT_BODY)
                .color(t.text_3),
        );
        return;
    };
    let gstin = details.and_then(|p| p.gstin.as_ref());
    let uin = details.and_then(|p| p.uin.as_ref());
    if let Some(gstin) = gstin {
        ui.horizontal(|ui| {
            let number = ui.label(RichText::new(gstin.as_str()).size(TEXT_BODY).color(t.text));
            // A `Gstin` exists only after `Gstin::parse`, which checks the check character. The
            // cell is a quarter of the row: a badge wider than it would push the whole sheet, and
            // the amounts with it, past the window's edge.
            let check = tr.t("invoice.check_ok");
            if badge_in_room(ui, BadgeKind::Ok, &check).is_none() {
                say_check(ui, number, gstin.as_str(), &check);
            }
        });
    } else if let Some(uin) = uin {
        let text = tr.tf("invoice.uin_line", &[("uin", uin.as_str())]);
        ui.label(RichText::new(text).size(TEXT_BODY).color(t.text));
    } else {
        let overseas = super::export::zero_rated_party(details) == Some(ZeroRatedParty::Overseas);
        let text = if overseas {
            crate::i18n::lit("Outside India: no GSTIN")
        } else if super::party_registration::registration_unset(masters, party) {
            tr.t("invoice.registration.not_set")
        } else {
            tr.t("invoice.unregistered")
        };
        ui.label(RichText::new(text).size(TEXT_BODY).color(t.text_2));
    }
}

/// The e-Invoice cell (index.html: "JSON ready (INV-01)", "Not ready" with the reason, "Not
/// applicable: B2C"). It says "JSON ready" only when the API mapped this invoice to the schema;
/// until it has answered the cell shows a dash, as the tax box does.
fn einvoice_cell(
    ui: &mut Ui,
    masters: &Masters,
    party: Option<LedgerId>,
    details: Option<&PartyDetails>,
    state: &EInvoiceState,
) {
    let t = tokens(ui);
    let Some(party) = party else {
        return;
    };
    // An export maps too: the buyer outside India is named URP (`ledgerly_api::einvoice`).
    let mapped =
        details.is_some_and(|p| p.gstin.is_some() || p.registration == RegistrationType::Overseas);
    // No source read says whether an e-invoice covers a supply to a UIN holder, so none is made
    // and the cell does not call it B2C (round s74).
    let uin_holder = details.is_some_and(|p| p.registration == RegistrationType::Uin);
    if uin_holder {
        ui.label(
            RichText::new(crate::i18n::t("invoice.einvoice_uin"))
                .size(TEXT_BODY)
                .color(t.text_2),
        );
        return;
    }
    // Not B2C: nothing says yet what the party is.
    if super::party_registration::registration_unset(masters, party) {
        ui.label(
            RichText::new(crate::i18n::t("invoice.registration.not_set"))
                .size(TEXT_BODY)
                .color(t.text_2),
        );
        return;
    }
    if !mapped {
        ui.label(
            RichText::new(crate::i18n::lit("Not applicable: B2C"))
                .size(TEXT_BODY)
                .color(t.text_2),
        );
        return;
    }
    match state {
        EInvoiceState::Unknown | EInvoiceState::Checking(_) => {
            ui.label(RichText::new("\u{2013}").size(TEXT_BODY).color(t.text_3));
        }
        EInvoiceState::Ready => {
            // The badge alone: no version note for an upload this release does not make (UX
            // review F-33).
            badge_with_icon(
                ui,
                BadgeKind::Accent,
                &crate::i18n::lit("JSON ready (INV-01)"),
                Some(Icon::File),
            );
        }
        EInvoiceState::NotReady(reason) => {
            ui.horizontal_wrapped(|ui| {
                badge_with_icon(
                    ui,
                    BadgeKind::Warn,
                    &crate::i18n::lit("Not ready"),
                    Some(Icon::Alert),
                );
                ui.label(RichText::new(reason).size(TEXT_META).color(t.text_3));
            });
        }
    }
}

/// The "Applicable for Reverse Charge" readout: Yes or No, then where it comes from (the first
/// marked ledger or item of the lines), or that F12 set it for this purchase.
fn rc_readout(marked: bool, source: Option<&str>) -> (String, String) {
    let tr = &crate::i18n::current();
    let answer = tr.t(if marked { "invoice.yes" } else { "invoice.no" });
    let after = match source {
        Some(source) => tr.tf("invoice.rc_from", &[("source", source)]),
        None => tr.t("invoice.rc_set_here"),
    };
    (answer, after)
}

/// The reverse-charge fields of a purchase's head: the readout (F12 changes it) and, when
/// `supply` is given (the purchase is marked), the supply date box, flagged while empty.
fn rc_fields(
    ui: &mut Ui,
    total: f32,
    cx: &mut Cx<'_>,
    base: Id,
    text: &(String, String),
    supply: Option<&mut String>,
    supply_shown: Option<String>,
) -> Vec<(&'static str, Rect)> {
    let mut out = Vec::new();
    let shown = sheet::fld(
        ui,
        total,
        1,
        |ui| {
            sheet::caption(
                ui,
                &crate::i18n::lit("Applicable for Reverse Charge"),
                Some("F12"),
            );
        },
        |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                cell_text(ui, &text.0, true);
                cell_text(ui, &text.1, false);
            });
        },
    );
    out.push(("Applicable for Reverse Charge", shown.response.rect));
    if let Some(supply) = supply {
        let empty = supply.trim().is_empty();
        let shown = sheet::fld(
            ui,
            total,
            1,
            |ui| sheet::caption(ui, &crate::i18n::lit("Supply date"), None),
            |ui| {
                let s = FieldSpec {
                    id: base.with("supply-date"),
                    field: Field::SupplyDate,
                    name: "Supply date",
                    hint: "dd-mm-yyyy",
                };
                let style = Style {
                    invalid: empty,
                    ..BOXED
                };
                text_field_shown(ui, cx, &s, supply, style, supply_shown);
            },
        );
        out.push(("Supply date", shown.response.rect));
    }
    out
}

/// The tax box for an answer the engine computed: its rows, then the invoice total with its
/// engine tag, and the total in words.
fn tax_box(ui: &mut Ui, block: &GstBlock, kind: InvoiceKind) {
    let tr = &crate::i18n::current();
    let rows = tax_rows_for(block, kind, tr);
    let total = format::amount(block.invoice_total);
    sheet::taxbox(
        ui,
        &rows,
        Some(&Total {
            label: &total_label(kind, tr),
            value: &total,
            tag: Some(ProvKind::Engine),
            bad: false,
        }),
    );
    // A purchase marked reverse charge: the tax the company owes, from the engine, in a box of
    // its own (index.html, purchase.reverse-charge).
    let rows = reverse_charge_rows(block, tr);
    if !rows.is_empty() {
        ui.add_space(8.0);
        sheet::taxbox_titled(ui, &rows);
    }
    // A purchase from a supplier that charges no tax says why under the box (round s75).
    if let Some(text) = super::no_tax_line(block) {
        let t = tokens(ui);
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(para_text(&text, crate::theme::TEXT_META, t.text_2));
            prov(ui, ProvKind::Engine);
        });
    }
    // The purchase's box has the eligible input credit under it (index.html, purchase `.meta`).
    if let Some((label, value)) = super::itc_line_text(block) {
        let t = tokens(ui);
        let label = crate::i18n::lit(&label);
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(para_text(&label, crate::theme::TEXT_META, t.text_2));
            prov(ui, ProvKind::Engine);
            ui.label(
                RichText::new(value)
                    .size(crate::theme::TEXT_META)
                    .font(crate::ui::bold_font(ui, crate::theme::TEXT_META))
                    .color(t.text),
            );
        });
    }
    // Only the sales invoice's box has the total in words under it (index.html:1321).
    match kind {
        InvoiceKind::Sales => sheet::words(ui, &amount_in_words(block.invoice_total)),
        InvoiceKind::Purchase | InvoiceKind::CreditNote | InvoiceKind::DebitNote => {}
    }
}

/// The rows of the "You pay under reverse charge" box of a purchase the engine priced under reverse
/// charge, as (label, amount): the title row with no amount, then each tax head the engine
/// returned that is not nothing, CGST, SGST, UTGST, IGST in that order (index.html,
/// purchase.reverse-charge). Empty when the engine gave no reverse-charge tax. Nothing is added
/// here.
#[must_use]
pub fn reverse_charge_rows(block: &GstBlock, tr: &Tr) -> Vec<(String, String)> {
    let Some(owed) = &block.reverse_charge else {
        return Vec::new();
    };
    let totals = &owed.totals;
    let mut rows = vec![(tr.t("invoice.rc_pay"), String::new())];
    rows.extend(
        [
            ("CGST", totals.cgst),
            ("SGST", totals.sgst),
            ("UTGST", totals.utgst),
            ("IGST", totals.igst),
        ]
        .into_iter()
        .filter(|(_, amount)| !amount.is_zero())
        .map(|(head, amount)| (head.to_owned(), format::amount(amount))),
    );
    rows
}

/// The label of the total row: "Note total" on a note (index.html:2038), else "Invoice total".
/// The note under the empty totals: why tax is not shown yet, in one sentence.
fn tax_after_complete(tr: &Tr, why: &str) -> String {
    // The text ends in its own full stop; a reason that already ends a sentence keeps one.
    let why = why.strip_suffix('.').unwrap_or(why);
    tr.tf("invoice.tax_after_complete", &[("why", why)])
}

fn total_label(kind: InvoiceKind, tr: &Tr) -> String {
    tr.lit(match kind {
        InvoiceKind::CreditNote | InvoiceKind::DebitNote => "Note total",
        InvoiceKind::Sales | InvoiceKind::Purchase => "Invoice total",
    })
}

/// The title of the type-ahead list for the open picker.
fn list_caption(focus: Field, tr: &Tr) -> String {
    tr.lit(match focus {
        Field::Party => "Parties",
        Field::Item(_) => "Stock items",
        Field::Account | Field::Ledger(_) => "Ledgers",
        Field::Export(ExportField::PortCode) => "Port codes",
        Field::Date
        | Field::Number
        | Field::ReceivedIn
        | Field::Place
        | Field::Reference
        | Field::ReferenceDate
        | Field::SupplyDate
        | Field::Accepted
        | Field::DeliveryAddress
        | Field::DeliveryState
        | Field::Delivery(_)
        | Field::Qty(_)
        | Field::Billed(_)
        | Field::Rate(_)
        | Field::Discount(_)
        | Field::Amount(_)
        | Field::LedgerAmount(_)
        | Field::BillKind(_)
        | Field::BillName(_)
        | Field::BillAmount(_)
        | Field::Export(_)
        | Field::Narration => "Choices",
    })
}

/// The save question at the foot of the sheet (index.html `savebar`): a green bar with the
/// question in bold, then Yes and No.
fn save_bar(ui: &mut Ui, clicks: &mut Option<Click>, title: &str) {
    let t = tokens(ui);
    let width = ui.available_width() - 32.0;
    let drawn = Frame::new()
        .outer_margin(Margin {
            left: 16,
            right: 16,
            top: 0,
            bottom: 16,
        })
        .fill(t.ok_soft)
        .corner_radius(crate::theme::RADIUS_S)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(width - 24.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                crate::ui::icon::icon(ui, crate::ui::icon::Icon::Save, t.ok);
                let mut job = egui::text::LayoutJob::default();
                let line = crate::ui::line_height(crate::theme::TEXT_META);
                job.append(
                    title,
                    0.0,
                    egui::TextFormat {
                        font_id: crate::ui::bold_font(ui, crate::theme::TEXT_META),
                        color: t.ok,
                        line_height: Some(line),
                        ..egui::TextFormat::default()
                    },
                );
                job.append(
                    &crate::i18n::t("invoice.save_bar_tail"),
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::proportional(crate::theme::TEXT_META),
                        color: t.ok,
                        line_height: Some(line),
                        ..egui::TextFormat::default()
                    },
                );
                ui.label(job);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button(
                        ui,
                        &crate::i18n::t("invoice.no"),
                        Some("Esc"),
                        ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        *clicks = Some(Click::Cancel);
                    }
                    if button(
                        ui,
                        &crate::i18n::t("invoice.yes"),
                        Some("Enter"),
                        ButtonKind::Primary,
                    )
                    .clicked()
                    {
                        *clicks = Some(Click::Save);
                    }
                });
            });
        });
    // The bar is the question the keyboard is on: scroll to it when the sheet is taller than the
    // window, so it is never cut off at the foot.
    ui.scroll_to_rect(drawn.response.rect, Some(egui::Align::BOTTOM));
}

impl ItemInvoiceScreen {
    /// The lines of the table as the screen shows them, for the invoice as it stands. The
    /// engine's answer fills the GST and amount cells only when it is for exactly this invoice.
    #[must_use]
    pub fn lines_shown(&self, masters: &Masters) -> Vec<LineShown> {
        let computed: Option<&GstBlock> = self.shown_block(masters);
        let plain = computed.is_some_and(|block| block.stored.is_none());
        let focused_row = row_of(self.focus);
        let mut engine_line = 0_usize;
        let mut shown = Vec::with_capacity(self.draft.rows.len());
        for (i, row) in self.draft.rows.iter().enumerate() {
            let focused = focused_row == Some(i);
            let number = i.saturating_add(1);
            if row.is_blank() {
                shown.push(LineShown {
                    number,
                    hsn: String::new(),
                    unit: String::new(),
                    gst: String::new(),
                    amount: String::new(),
                    problem: None,
                    focused,
                });
                continue;
            }
            // The engine's lines are the valid non-blank rows, in order
            // (`InvoiceDraft::build_partial`).
            let problem = line_amount(masters, row, number).err();
            let engine = if problem.is_none() {
                let at = engine_line;
                engine_line = engine_line.saturating_add(1);
                computed.and_then(|block| block.lines.get(at))
            } else {
                None
            };
            let item = row.item.and_then(|id| masters.stock_items.get(&id));
            // HSN is a GST code: a company without GST shows none.
            let hsn = item
                .filter(|_| self.draft.gst_enabled)
                .and_then(|item| item.hsn.as_ref())
                .map_or_else(String::new, |h| h.as_str().to_owned());
            let unit = item
                .and_then(|item| masters.units.get(&item.unit))
                .map_or_else(String::new, |u| u.symbol.clone());
            shown.push(LineShown {
                number,
                hsn,
                unit,
                // An invoice without GST has no rate to show (its block stores no GST).
                gst: engine.filter(|_| !plain).map_or_else(String::new, |line| {
                    format!("{}%", line.rate_percent.normalize())
                }),
                amount: engine.map_or_else(String::new, |line| format::amount(line.taxable)),
                problem: problem.map(|e| format::sentence(&e.to_string())),
                focused,
            });
        }
        shown
    }

    /// The head: the fields in four equal columns, the party across two (`.vhead`). Date and the
    /// sales ledger read as plain values until the keyboard is on them (index.html:1287, `.ro`);
    /// the e-Invoice cell says what this build can say about it.
    fn draw_head(&mut self, ui: &mut Ui, base: Id, masters: &Masters, cx: &mut Cx<'_>) {
        match self.draft.kind {
            InvoiceKind::Sales => self.draw_head_sales(ui, base, masters, cx),
            InvoiceKind::Purchase | InvoiceKind::CreditNote | InvoiceKind::DebitNote => {
                self.draw_head_bill(ui, base, masters, cx);
            }
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one block of header fields, each named by its caption"
    )]
    fn draw_head_sales(&mut self, ui: &mut Ui, base: Id, masters: &Masters, cx: &mut Cx<'_>) {
        // The ledger a cash sale's value was received in, kept as saved (mock
        // `sales-invoice.alter-cash`).
        let received = self
            .draft
            .received_in
            .and_then(|l| masters.ledgers.get(&l))
            .map(|l| l.name.clone());
        let kind = self.draft.caption_kind();
        // A company without GST has no place of supply, party GSTIN or e-invoice (round s27).
        let gst = self.draft.gst_enabled;
        let mode = self.draft.mode;
        // The Voucher no. box: Manual, or Automatic (Manual Override) with its line saying what
        // was prefilled (round s40, mock `sales-invoice.manual-override`).
        let required = self.shows_number_box();
        let number_hint = self.number_hint();
        let number_word = if self.draft.number_required {
            "Required"
        } else {
            ""
        };
        let party = self.draft.party;
        let details = self.draft.shown_party(masters, self.fy);
        let fy = self.fy;
        let date_value = parse_entry_date(&self.draft.date_text, fy).ok();
        let date_plain = cx.focus != Field::Date && date_value.is_some();
        let locked = self.locked_on().is_some();
        let account_plain = cx.focus != Field::Account && self.draft.account.is_some();
        let spec = |id: &str, name: &'static str, field: Field, hint: &'static str| FieldSpec {
            id: base.with(id),
            field,
            name,
            hint,
        };
        let mut fields: Vec<(&'static str, Rect)> = Vec::new();
        let mut note_field = |name: &'static str, rect: Rect| fields.push((name, rect));
        sheet::head(ui, |ui, total| {
            sheet::head_row(ui, |ui| {
                let shown = sheet::fld(
                    ui,
                    total,
                    1,
                    |ui| sheet::caption(ui, &crate::i18n::lit("Date"), Some("F2")),
                    |ui| {
                        // Bare like the mock's read-only date until the keyboard is on it; it
                        // stays a field, so Tab and a screen reader still reach it.
                        let s = spec("date", "Date", Field::Date, "dd-mm-yyyy");
                        let style = if date_plain { CELL } else { BOXED };
                        let shown = date_value
                            .filter(|_| date_plain)
                            .map(crate::ui::format::date);
                        let width = shown.as_ref().map(|text| {
                            ui.painter()
                                .layout_no_wrap(
                                    text.clone(),
                                    egui::FontId::proportional(crate::theme::TEXT_INPUT),
                                    egui::Color32::PLACEHOLDER,
                                )
                                .size()
                                .x
                        });
                        let field =
                            text_field_shown(ui, cx, &s, &mut self.draft.date_text, style, shown);
                        // index.html:1359: a date on or before the lock date wears a "Locked"
                        // badge right after the value.
                        if let (true, Some(width)) = (locked, width) {
                            crate::ui::badge::paint_badge_with_icon(
                                ui,
                                field.rect.left() + DATE_TEXT_INSET + width + 8.0,
                                field.rect.center().y,
                                crate::ui::badge::BadgeKind::Bad,
                                &crate::i18n::lit("Locked"),
                                Some(crate::ui::icon::Icon::Lock),
                            );
                        }
                    },
                );
                note_field("Date", shown.response.rect);
                // As voucher: the party is typed on line 1 of the table (the product's Dr line),
                // so the head has no Party box.
                if mode != InvoiceMode::AsVoucher {
                    // The Received in box of a cash sale is a field (round s34, mock
                    // `sales-invoice.alter-cash`): a cash or bank ledger, or empty for credit.
                    if let Some(text) = self.draft.received_text.as_mut() {
                        let shown = sheet::fld(
                            ui,
                            total,
                            1,
                            |ui| sheet::caption(ui, &crate::i18n::lit("Received in"), None),
                            |ui| {
                                let s = spec(
                                    "received",
                                    "Received in",
                                    Field::ReceivedIn,
                                    "cash or bank ledger",
                                );
                                text_field(ui, cx, &s, text, BOXED);
                                ui.label(
                                    RichText::new(crate::i18n::t("invoice.received_in.hint"))
                                        .size(crate::theme::TEXT_META)
                                        .color(tokens(ui).text_2),
                                );
                            },
                        );
                        note_field("Received in", shown.response.rect);
                    }
                    let label = party_caption(kind, received.is_some());
                    let shown = sheet::fld(
                        ui,
                        total,
                        2,
                        |ui| sheet::caption(ui, label, None),
                        |ui| {
                            let s = spec("party", label, Field::Party, "type to search");
                            text_field(ui, cx, &s, &mut self.draft.party_text, BOXED);
                        },
                    );
                    note_field(label, shown.response.rect);
                }
                if gst {
                    let outside = self.zero_rated == Some(ZeroRatedParty::Overseas);
                    let shown = sheet::fld(
                        ui,
                        total,
                        1,
                        |ui| sheet::caption(ui, &crate::i18n::lit("Place of supply"), None),
                        |ui| {
                            if outside {
                                // IGST Act s.7(5): an export is inter-State; its place is not asked.
                                sheet::read_only(ui, |ui| {
                                    ui.label(
                                        RichText::new(crate::i18n::lit("Outside India"))
                                            .size(TEXT_BODY)
                                            .color(tokens(ui).text),
                                    );
                                });
                            } else {
                                let s =
                                    spec("place", "Place of supply", Field::Place, "code or name");
                                text_field(ui, cx, &s, &mut self.draft.place_text, BOXED);
                            }
                        },
                    );
                    note_field("Place of supply", shown.response.rect);
                } else {
                    match mode {
                        InvoiceMode::Item => {
                            let label = kind.account_label();
                            let shown = sheet::fld(
                                ui,
                                total,
                                1,
                                |ui| sheet::caption(ui, label, None),
                                |ui| {
                                    let s =
                                        spec("account", label, Field::Account, "type to search");
                                    let style = if account_plain { CELL } else { BOXED };
                                    text_field(ui, cx, &s, &mut self.draft.account_text, style);
                                },
                            );
                            note_field(label, shown.response.rect);
                        }
                        // The sales FAQ: no Sales ledger field in accounting invoice mode.
                        InvoiceMode::Accounting | InvoiceMode::AsVoucher => {
                            ui.allocate_space(egui::vec2(sheet::span_width(total, 1), 0.0));
                        }
                    }
                }
            });
            sheet::head_row(ui, |ui| {
                if gst {
                    let shown = sheet::fld(
                        ui,
                        total,
                        1,
                        |ui| sheet::caption(ui, &crate::i18n::lit("Party GSTIN"), None),
                        |ui| {
                            sheet::read_only(ui, |ui| {
                                gstin_line(ui, masters, party, details.as_deref());
                            });
                        },
                    );
                    note_field("Party GSTIN", shown.response.rect);
                    match mode {
                        InvoiceMode::Item => {
                            let label = kind.account_label();
                            let shown = sheet::fld(
                                ui,
                                total,
                                1,
                                |ui| sheet::caption(ui, label, None),
                                |ui| {
                                    let s =
                                        spec("account", label, Field::Account, "type to search");
                                    let style = if account_plain { CELL } else { BOXED };
                                    text_field(ui, cx, &s, &mut self.draft.account_text, style);
                                },
                            );
                            note_field(label, shown.response.rect);
                        }
                        // The sales FAQ: no Sales ledger field in accounting invoice mode.
                        InvoiceMode::Accounting | InvoiceMode::AsVoucher => {
                            ui.allocate_space(egui::vec2(sheet::span_width(total, 1), 0.0));
                        }
                    }
                }
                // As voucher the reference is the voucher's own "Reference No." (round s32: F12
                // "Provide Supplier Inv/Ref No. and Date", or Ctrl+I for one voucher,
                // help.tallysolutions.com/tally-prime/accounting/accounting-faq/, read 2026-12-06;
                // mock `sales-invoice.as-voucher`), and there is no e-Invoice cell.
                let voucher_mode = mode == InvoiceMode::AsVoucher;
                let label = if voucher_mode {
                    "Reference no."
                } else {
                    kind.reference_label()
                };
                let shown = sheet::fld(
                    ui,
                    total,
                    1,
                    |ui| sheet::caption(ui, label, None),
                    |ui| {
                        let s = spec("ref", label, Field::Reference, "");
                        text_field(ui, cx, &s, &mut self.draft.reference_text, BOXED);
                    },
                );
                note_field(label, shown.response.rect);
                if voucher_mode {
                    // Nothing more in the head as voucher.
                } else if let Some(label) = kind.reference_date_label() {
                    let shown = sheet::fld(
                        ui,
                        total,
                        1,
                        |ui| sheet::caption(ui, label, None),
                        |ui| {
                            let s = spec("ref-date", label, Field::ReferenceDate, "dd-mm-yyyy");
                            text_field(ui, cx, &s, &mut self.draft.reference_date_text, BOXED);
                        },
                    );
                    note_field(label, shown.response.rect);
                } else if gst {
                    let shown = sheet::fld(
                        ui,
                        total,
                        1,
                        |ui| sheet::caption(ui, &crate::i18n::lit("e-Invoice"), None),
                        |ui| {
                            sheet::read_only(ui, |ui| {
                                let state =
                                    if matches!(self.gst_status(masters), GstStatus::Computed(_)) {
                                        &self.einvoice
                                    } else {
                                        &EInvoiceState::Unknown
                                    };
                                einvoice_cell(ui, masters, party, details.as_deref(), state);
                            });
                        },
                    );
                    note_field("e-Invoice", shown.response.rect);
                }
            });
            // The head's four columns: the export fields wrap onto a second row.
            for row in export_fields(self.zero_rated).chunks(4) {
                sheet::head_row(ui, |ui| {
                    for &field in row {
                        let (id, name, hint) = export_spec(field);
                        let shown = sheet::fld(
                            ui,
                            total,
                            1,
                            |ui| sheet::caption(ui, &crate::i18n::lit(name), None),
                            |ui| {
                                let s = spec(id, name, Field::Export(field), hint);
                                text_field(ui, cx, &s, self.draft.export.text_mut(field), BOXED);
                                // Round s43 (mock `sales-invoice.export`): a code the e-invoice
                                // Port Codes master lists shows its port's name under it.
                                if field == ExportField::PortCode
                                    && let Some(port) = ledgerly_model::port::port_name(
                                        &self.draft.export.port_code,
                                    )
                                {
                                    sheet::hint(ui, port);
                                }
                                // Round s67 (mock `sales-invoice.export-service`).
                                if field == ExportField::ServicePlace {
                                    let said = if matches!(
                                        self.draft.export.service_place(),
                                        Ok(Some("outside_india"))
                                    ) {
                                        "IGST Act s.13 puts it outside India: an export of services"
                                    } else {
                                        "Outside India or In India · read for a service line"
                                    };
                                    sheet::hint(ui, &crate::i18n::lit(said));
                                }
                            },
                        );
                        note_field(name, shown.response.rect);
                    }
                });
            }
            if required {
                sheet::head_row(ui, |ui| {
                    let shown = sheet::fld(
                        ui,
                        total,
                        1,
                        |ui| sheet::caption(ui, &crate::i18n::lit("Voucher no."), None),
                        |ui| {
                            let s = spec("number", "Voucher no.", Field::Number, number_word);
                            text_field(ui, cx, &s, &mut self.draft.number_text, BOXED);
                            if let Some(hint) = &number_hint {
                                sheet::hint(ui, hint);
                            }
                        },
                    );
                    note_field("Voucher no.", shown.response.rect);
                });
            }
        });
        self.shown.fields = fields;
    }

    /// The head of a purchase (index.html:1992-1998) and of a credit or debit note
    /// (index.html:2029-2033): every box reads as plain text until the keyboard is on it, the
    /// party is followed by its GSTIN and badge, and there is no "Party GSTIN" or e-Invoice cell.
    ///
    /// A purchase: row one Supplier bill no., Bill date, Supplier (two columns), in the order the
    /// keyboard goes (TallyPrime asks "Supplier Invoice No." and its date before "Party A/c name":
    /// help.tallysolutions.com/gst-purchases-tally/, read 2026-12-21); row two Purchase ledger,
    /// Place of supply, Date. The mock has no Date; the voucher still has one, so it sits in the
    /// free cell. A note: row one Party (two columns), Date, Place of supply; row two the
    /// invoice it is against, its date and the sales or purchase ledger. The mock's Reason box is
    /// not drawn: the voucher has nowhere to keep it (see `design/PARITY-GAPS.md`).
    #[expect(
        clippy::too_many_lines,
        reason = "one block of header fields, each named by its caption"
    )]
    fn draw_head_bill(&mut self, ui: &mut Ui, base: Id, masters: &Masters, cx: &mut Cx<'_>) {
        // The ledger a cash sale's value was received in, kept as saved (mock
        // `sales-invoice.alter-cash`).
        let received = self
            .draft
            .received_in
            .and_then(|l| masters.ledgers.get(&l))
            .map(|l| l.name.clone());
        let kind = self.draft.caption_kind();
        // A company without GST has no place of supply and no GSTIN to show (round s27).
        let gst = self.draft.gst_enabled;
        let purchase = match kind {
            InvoiceKind::Purchase => true,
            InvoiceKind::Sales | InvoiceKind::CreditNote | InvoiceKind::DebitNote => false,
        };
        let mode = self.draft.mode;
        // The Voucher no. box: Manual, or Automatic (Manual Override) with its line saying what
        // was prefilled (round s40, mock `sales-invoice.manual-override`).
        let required = self.shows_number_box();
        let number_hint = self.number_hint();
        let number_word = if self.draft.number_required {
            "Required"
        } else {
            ""
        };
        let party = self.draft.party;
        let details = self.draft.shown_party(masters, self.fy);
        let fy = self.fy;
        let date_value = parse_entry_date(&self.draft.date_text, fy).ok();
        let date_shown = date_value
            .filter(|_| cx.focus != Field::Date)
            .map(crate::ui::format::date);
        let ref_date_shown = self
            .draft
            .reference_date(fy)
            .ok()
            .flatten()
            .filter(|_| cx.focus != Field::ReferenceDate)
            .map(crate::ui::format::date);
        let place_shown = super::parse_place(&self.draft.place_text)
            .ok()
            .filter(|_| cx.focus != Field::Place)
            .map(place_label);
        // "Applicable for Reverse Charge" on a purchase: shown when the lines' ledgers or items mark
        // it, or F12 set it for this purchase; the supply date is asked when it is marked.
        let marked = self.draft.is_reverse_charge(masters);
        self.marked = marked;
        let rc_text = self.reverse_charge_readout(masters);
        let supply_shown = parse_entry_date(&self.draft.supply_date_text, fy)
            .ok()
            .filter(|_| cx.focus != Field::SupplyDate)
            .map(crate::ui::format::date);
        let style_of = |plain: bool| if plain { CELL } else { BOXED };
        let account_plain = cx.focus != Field::Account && self.draft.account.is_some();
        let reference_plain =
            cx.focus != Field::Reference && !self.draft.reference_text.trim().is_empty();
        let spec = |id: &str, name: &'static str, field: Field, hint: &'static str| FieldSpec {
            id: base.with(id),
            field,
            name,
            hint,
        };
        let mut fields: Vec<(&'static str, Rect)> = Vec::new();
        let mut note_field = |name: &'static str, rect: Rect| fields.push((name, rect));
        sheet::head(ui, |ui, total| {
            sheet::head_row(ui, |ui| {
                if purchase {
                    let label = kind.reference_label();
                    let shown = sheet::fld(
                        ui,
                        total,
                        1,
                        |ui| sheet::caption(ui, label, None),
                        |ui| {
                            let s = spec("ref", label, Field::Reference, "");
                            text_field(
                                ui,
                                cx,
                                &s,
                                &mut self.draft.reference_text,
                                style_of(reference_plain),
                            );
                        },
                    );
                    note_field(label, shown.response.rect);
                    if let Some(label) = kind.reference_date_label() {
                        let shown = sheet::fld(
                            ui,
                            total,
                            1,
                            |ui| sheet::caption(ui, label, None),
                            |ui| {
                                let s = spec("ref-date", label, Field::ReferenceDate, "dd-mm-yyyy");
                                let style = style_of(ref_date_shown.is_some());
                                text_field_shown(
                                    ui,
                                    cx,
                                    &s,
                                    &mut self.draft.reference_date_text,
                                    style,
                                    ref_date_shown.clone(),
                                );
                            },
                        );
                        note_field(label, shown.response.rect);
                    }
                }
                // As voucher: the party is line 1 of the table, not a head box.
                if mode != InvoiceMode::AsVoucher {
                    received_in_field(ui, total, received.as_deref());
                    let label = party_caption(kind, received.is_some());
                    let shown = sheet::fld(
                        ui,
                        total,
                        2,
                        |ui| sheet::caption(ui, label, None),
                        |ui| {
                            let s = spec("party", label, Field::Party, "type to search");
                            party_inline(
                                ui,
                                cx,
                                &s,
                                &mut self.draft.party_text,
                                details.as_deref(),
                                party,
                                gst,
                            );
                        },
                    );
                    note_field(label, shown.response.rect);
                }
                if !purchase {
                    let shown = sheet::fld(
                        ui,
                        total,
                        1,
                        |ui| sheet::caption(ui, &crate::i18n::lit("Date"), None),
                        |ui| {
                            let s = spec("date", "Date", Field::Date, "dd-mm-yyyy");
                            let style = style_of(date_shown.is_some());
                            text_field_shown(
                                ui,
                                cx,
                                &s,
                                &mut self.draft.date_text,
                                style,
                                date_shown.clone(),
                            );
                        },
                    );
                    note_field("Date", shown.response.rect);
                    if gst {
                        let shown = sheet::fld(
                            ui,
                            total,
                            1,
                            |ui| sheet::caption(ui, &crate::i18n::lit("Place of supply"), None),
                            |ui| {
                                let s =
                                    spec("place", "Place of supply", Field::Place, "code or name");
                                let style = style_of(place_shown.is_some());
                                text_field_shown(
                                    ui,
                                    cx,
                                    &s,
                                    &mut self.draft.place_text,
                                    style,
                                    place_shown.clone(),
                                );
                            },
                        );
                        note_field("Place of supply", shown.response.rect);
                    }
                }
            });
            sheet::head_row(ui, |ui| {
                if purchase {
                    let label = kind.account_label();
                    if mode == InvoiceMode::Item {
                        let shown = sheet::fld(
                            ui,
                            total,
                            1,
                            |ui| sheet::caption(ui, label, None),
                            |ui| {
                                let s = spec("account", label, Field::Account, "type to search");
                                let style = style_of(account_plain);
                                text_field(ui, cx, &s, &mut self.draft.account_text, style);
                            },
                        );
                        note_field(label, shown.response.rect);
                    } else if rc_text.is_none() {
                        ui.allocate_space(egui::vec2(sheet::span_width(total, 1), 0.0));
                    }
                    if gst {
                        let shown = sheet::fld(
                            ui,
                            total,
                            1,
                            |ui| sheet::caption(ui, &crate::i18n::lit("Place of supply"), None),
                            |ui| {
                                let s =
                                    spec("place", "Place of supply", Field::Place, "code or name");
                                let style = style_of(place_shown.is_some());
                                text_field_shown(
                                    ui,
                                    cx,
                                    &s,
                                    &mut self.draft.place_text,
                                    style,
                                    place_shown.clone(),
                                );
                            },
                        );
                        note_field("Place of supply", shown.response.rect);
                    }
                    let shown = sheet::fld(
                        ui,
                        total,
                        1,
                        |ui| sheet::caption(ui, &crate::i18n::lit("Date"), Some("F2")),
                        |ui| {
                            let s = spec("date", "Date", Field::Date, "dd-mm-yyyy");
                            let style = style_of(date_shown.is_some());
                            text_field_shown(
                                ui,
                                cx,
                                &s,
                                &mut self.draft.date_text,
                                style,
                                date_shown.clone(),
                            );
                        },
                    );
                    note_field("Date", shown.response.rect);
                    if mode != InvoiceMode::Item
                        && let Some(text) = &rc_text
                    {
                        for (name, rect) in rc_fields(
                            ui,
                            total,
                            cx,
                            base,
                            text,
                            marked.then_some(&mut self.draft.supply_date_text),
                            supply_shown.clone(),
                        ) {
                            note_field(name, rect);
                        }
                    }
                } else {
                    let label = kind.reference_label();
                    let shown = sheet::fld(
                        ui,
                        total,
                        1,
                        |ui| sheet::caption(ui, label, None),
                        |ui| {
                            let s = spec("ref", label, Field::Reference, "");
                            text_field(
                                ui,
                                cx,
                                &s,
                                &mut self.draft.reference_text,
                                style_of(reference_plain),
                            );
                        },
                    );
                    note_field(label, shown.response.rect);
                    if let Some(label) = kind.reference_date_label() {
                        let shown = sheet::fld(
                            ui,
                            total,
                            1,
                            |ui| sheet::caption(ui, label, None),
                            |ui| {
                                let s = spec("ref-date", label, Field::ReferenceDate, "dd-mm-yyyy");
                                let style = style_of(ref_date_shown.is_some());
                                text_field_shown(
                                    ui,
                                    cx,
                                    &s,
                                    &mut self.draft.reference_date_text,
                                    style,
                                    ref_date_shown.clone(),
                                );
                            },
                        );
                        note_field(label, shown.response.rect);
                    }
                    if mode == InvoiceMode::Item {
                        let label = kind.account_label();
                        let shown = sheet::fld(
                            ui,
                            total,
                            1,
                            |ui| sheet::caption(ui, label, None),
                            |ui| {
                                let s = spec("account", label, Field::Account, "type to search");
                                let style = style_of(account_plain);
                                text_field(ui, cx, &s, &mut self.draft.account_text, style);
                            },
                        );
                        note_field(label, shown.response.rect);
                    }
                }
            });
            if mode == InvoiceMode::Item
                && let Some(text) = &rc_text
            {
                sheet::head_row(ui, |ui| {
                    for (name, rect) in rc_fields(
                        ui,
                        total,
                        cx,
                        base,
                        text,
                        marked.then_some(&mut self.draft.supply_date_text),
                        supply_shown.clone(),
                    ) {
                        note_field(name, rect);
                    }
                });
            }
            if required {
                sheet::head_row(ui, |ui| {
                    let shown = sheet::fld(
                        ui,
                        total,
                        1,
                        |ui| sheet::caption(ui, &crate::i18n::lit("Voucher no."), None),
                        |ui| {
                            let s = spec("number", "Voucher no.", Field::Number, number_word);
                            text_field(ui, cx, &s, &mut self.draft.number_text, BOXED);
                            if let Some(hint) = &number_hint {
                                sheet::hint(ui, hint);
                            }
                        },
                    );
                    note_field("Voucher no.", shown.response.rect);
                });
            }
        });
        self.shown.fields = fields;
    }

    /// The GST rate the engine applied to each particular, as shown (`18%`), or empty for a
    /// blank particular and until the engine has answered for exactly this invoice. The engine's
    /// lines are the non-blank particulars, in order (`InvoiceDraft::build_voucher`).
    #[must_use]
    pub fn particular_rates(&self, masters: &Masters) -> Vec<String> {
        let computed: Option<&GstBlock> = self.shown_block(masters);
        let mut engine_line = 0_usize;
        let mut rates = Vec::with_capacity(self.draft.particulars.len());
        for (i, row) in self.draft.particulars.iter().enumerate() {
            if row.is_blank() || self.draft.particular_problem(masters, i, row).is_some() {
                rates.push(String::new());
                continue;
            }
            // As voucher: a GST ledger line is not a taxable line, the engine has none for it.
            if self.draft.mode == InvoiceMode::AsVoucher
                && row.ledger.is_some_and(|l| is_gst_tax_ledger(masters, l))
            {
                rates.push(String::new());
                continue;
            }
            // An invoice without GST has no rate to show (its block stores no GST).
            let engine = computed
                .filter(|block| block.stored.is_some())
                .and_then(|block| block.lines.get(engine_line));
            engine_line = engine_line.saturating_add(1);
            rates.push(engine.map_or_else(String::new, |line| {
                format!("{}%", line.rate_percent.normalize())
            }));
        }
        rates
    }

    /// The lines of an as-voucher entry as the table lists them: the party first on the side
    /// opposite the typed lines, each typed ledger, and the engine's round-off line after the
    /// last typed one. Every figure the engine owns (the party, a GST ledger, the round-off) is
    /// the engine's, formatted, and empty until it has answered for exactly this invoice.
    #[must_use]
    pub fn voucher_rows(&self, masters: &Masters) -> Vec<VoucherRow> {
        self.voucher_display(masters)
            .into_iter()
            .filter(|(at, row)| !matches!(at, RowAt::Typed(_)) || !row.ledger.is_empty())
            .map(|(_, row)| row)
            .collect()
    }

    /// The as-voucher rows with where each comes from, the blank entry rows included.
    fn voucher_display(&self, masters: &Masters) -> Vec<(RowAt, VoucherRow)> {
        let side_text = |side: DrCr| match side {
            DrCr::Dr => "Dr",
            DrCr::Cr => "Cr",
        };
        let typed_side = side_text(particular_side(self.draft.kind));
        let party_side = side_text(match particular_side(self.draft.kind) {
            DrCr::Dr => DrCr::Cr,
            DrCr::Cr => DrCr::Dr,
        });
        let block = self.shown_block(masters);
        let engine_amount = |ledger: LedgerId| {
            block
                .and_then(|b| b.ledger_lines.iter().find(|l| l.ledger == ledger))
                .map(|l| format::amount(l.amount.amount))
        };
        let name = |id: Option<LedgerId>, text: &str| {
            id.and_then(|id| masters.ledgers.get(&id))
                .map_or_else(|| text.trim().to_owned(), |l| l.name.clone())
        };
        let mut out = vec![(
            RowAt::Party,
            VoucherRow {
                ledger: name(self.draft.party, &self.draft.party_text),
                side: party_side,
                amount: self.draft.party.and_then(engine_amount).unwrap_or_default(),
            },
        )];
        let last_typed = self
            .draft
            .particulars
            .iter()
            .rposition(|r| !r.is_blank())
            .unwrap_or(0);
        for (i, row) in self.draft.particulars.iter().enumerate() {
            let engine_owns = row.ledger.is_some_and(|l| is_gst_tax_ledger(masters, l));
            let amount = match row.ledger {
                Some(l) if engine_owns => engine_amount(l).unwrap_or_default(),
                _ => format::grouped_text(&row.amount_text)
                    .unwrap_or_else(|| row.amount_text.trim().to_owned()),
            };
            out.push((
                RowAt::Typed(i),
                VoucherRow {
                    ledger: name(row.ledger, &row.ledger_text),
                    side: typed_side,
                    amount,
                },
            ));
            if i == last_typed {
                let known = |l: LedgerId| {
                    Some(l) == self.draft.party
                        || self.draft.particulars.iter().any(|r| r.ledger == Some(l))
                };
                let round = block.and_then(|b| b.ledger_lines.iter().find(|l| !known(l.ledger)));
                if let Some(line) = round {
                    out.push((
                        RowAt::Engine,
                        VoucherRow {
                            ledger: name(Some(line.ledger), ""),
                            side: side_text(line.amount.side),
                            amount: format::amount(line.amount.amount),
                        },
                    ));
                }
            }
        }
        out
    }

    /// The item table, or the particulars table of an accounting invoice.
    #[expect(
        clippy::too_many_lines,
        reason = "one table drawn column by column, each named by its heading"
    )]
    fn draw_lines(&mut self, ui: &mut Ui, base: Id, masters: &Masters, cx: &mut Cx<'_>) {
        if matches!(
            self.draft.mode,
            InvoiceMode::Accounting | InvoiceMode::AsVoucher
        ) {
            return self.draw_particulars(ui, base, masters, cx);
        }
        let shown = self.lines_shown(masters);
        let with_discount = self.discount_columns();
        let unit = match self.draft.kind {
            InvoiceKind::Sales => true,
            InvoiceKind::Purchase | InvoiceKind::CreditNote | InvoiceKind::DebitNote => false,
        };
        let blank_hint = match self.draft.kind {
            InvoiceKind::Purchase => "Item, or Enter on empty to finish",
            InvoiceKind::Sales | InvoiceKind::CreditNote | InvoiceKind::DebitNote => "",
        };
        let last_row = shown.len().saturating_sub(1);
        // The columns drawn, as their numbers in the widest table: Unit only on a sale, the two
        // extra columns only when asked for, HSN and GST only in a company with GST (round s27).
        let gst = self.draft.gst_enabled;
        let billed = self.billed_column();
        let col = |c: usize| match c {
            3 if billed => Some(ACTUAL_COL),
            _ => LINE_COLS_DISCOUNT.get(c).copied(),
        };
        let mut logical: Vec<usize> = (0..BILLED_COL)
            .filter(|&c| match c {
                2 | 8 => gst,
                4 => unit,
                6 | 7 => with_discount,
                _ => true,
            })
            .collect();
        if billed && let Some(at) = logical.iter().position(|&c| c == 3) {
            logical.insert(at.saturating_add(1), BILLED_COL);
        }
        // In a narrow window the columns that only repeat the item's own details give way, in this
        // order (Unit, HSN, the GST rate), so that every amount stays in the window.
        let room = ui.available_width().min(ui.clip_rect().width()) + 2.0;
        for extra in [4, 2, 8] {
            let cols: Vec<Col> = logical.iter().filter_map(|&c| col(c)).collect();
            if sheet::least_width(&cols) > room {
                logical.retain(|&c| c != extra);
            }
        }
        let cols: Vec<Col> = logical.iter().filter_map(|&c| col(c)).collect();
        let rows = &mut self.draft.rows;
        let rects = sheet::lines(
            ui,
            &cols,
            shown.len(),
            |r| shown.get(r).is_some_and(|l| l.focused),
            |ui, r, c| {
                let (Some(line), Some(cells)) = (shown.get(r), rows.get_mut(r)) else {
                    return;
                };
                let item_flag =
                    !line.focused && cells.item.is_none() && !cells.item_text.trim().is_empty();
                // Flagged once the keyboard leaves the line, never on arrival (UX review F-11).
                let qty_flag =
                    !line.focused && cells.item.is_some() && cells.qty_text.trim().is_empty();
                // Cell numbers below are those of the widest table.
                let Some(&c) = logical.get(c) else {
                    return;
                };
                // No hints in the cells: the mock's empty row is its number and nothing else.
                let spec = |id: &str, name: &'static str, field: Field| FieldSpec {
                    id: base.with((id, r)),
                    field,
                    name,
                    hint: "",
                };
                // The purchase's empty last row says how to finish (index.html:2001).
                let item_hint = if r == last_row && cells.is_blank() {
                    blank_hint
                } else {
                    ""
                };
                match c {
                    0 => cell_text(ui, &line.number.to_string(), false),
                    1 => {
                        let s = FieldSpec {
                            hint: item_hint,
                            ..spec("item", "Item", Field::Item(r))
                        };
                        let style = Style {
                            invalid: item_flag,
                            ..CELL
                        };
                        text_field(ui, cx, &s, &mut cells.item_text, style);
                    }
                    2 => cell_text(ui, &line.hsn, false),
                    3 => {
                        let s = spec("qty", "Qty", Field::Qty(r));
                        let style = Style {
                            invalid: qty_flag,
                            ..CELL_NUM
                        };
                        text_field(ui, cx, &s, &mut cells.qty_text, style);
                    }
                    4 => cell_text(ui, &line.unit, false),
                    5 => {
                        let s = spec("rate", "Rate", Field::Rate(r));
                        let shown = crate::ui::format::grouped_text(&cells.rate_text);
                        text_field_shown(ui, cx, &s, &mut cells.rate_text, CELL_NUM, shown);
                    }
                    6 => {
                        let s = spec("disc", "Discount", Field::Discount(r));
                        text_field(ui, cx, &s, &mut cells.discount_text, CELL_NUM);
                    }
                    7 => {
                        let s = spec("amt", "Amount", Field::Amount(r));
                        text_field(ui, cx, &s, &mut cells.amount_text, CELL_NUM);
                    }
                    8 => cell_text(ui, &line.gst, false),
                    9 => cell_text(ui, &line.amount, true),
                    BILLED_COL => {
                        let s = spec("billed", "Billed", Field::Billed(r));
                        text_field(ui, cx, &s, &mut cells.billed_text, CELL_NUM);
                    }
                    _ => {}
                }
            },
        );
        self.shown.heads = cols.iter().map(|c| c.label).zip(rects).collect();
        self.draw_itc_notes(ui, masters);
    }

    /// The as-voucher lines: the party first (an input: the product's Dr line), each typed ledger,
    /// the engine's round-off. The engine's round-off is read-only; a GST ledger's amount is the
    /// engine's.
    #[expect(
        clippy::too_many_lines,
        reason = "one table drawn column by column, each named by its heading"
    )]
    fn draw_voucher_lines(&mut self, ui: &mut Ui, base: Id, masters: &Masters, cx: &mut Cx<'_>) {
        let display = self.voucher_display(masters);
        let focused_row = match self.focus {
            Field::Ledger(i) | Field::LedgerAmount(i) => Some(i),
            Field::Date
            | Field::Number
            | Field::ReceivedIn
            | Field::Party
            | Field::Place
            | Field::Account
            | Field::Reference
            | Field::ReferenceDate
            | Field::SupplyDate
            | Field::Accepted
            | Field::DeliveryAddress
            | Field::DeliveryState
            | Field::Delivery(_)
            | Field::Item(_)
            | Field::Qty(_)
            | Field::Billed(_)
            | Field::Rate(_)
            | Field::Discount(_)
            | Field::Amount(_)
            | Field::BillKind(_)
            | Field::BillName(_)
            | Field::BillAmount(_)
            | Field::Export(_)
            | Field::Narration => None,
        };
        let party_focused = self.focus == Field::Party;
        let party_label = self.draft.kind.party_label();
        let mut party_rect: Option<Rect> = None;
        let party_text = &mut self.draft.party_text;
        let parts = &mut self.draft.particulars;
        let rects = sheet::lines(
            ui,
            &VOUCHER_COLS,
            display.len(),
            |r| {
                display.get(r).is_some_and(|(at, _)| match at {
                    RowAt::Typed(i) => focused_row == Some(*i),
                    RowAt::Party => party_focused,
                    RowAt::Engine => false,
                })
            },
            |ui, r, c| {
                let Some((at, shown)) = display.get(r) else {
                    return;
                };
                match (c, at) {
                    (0, _) => cell_text(ui, &r.saturating_add(1).to_string(), false),
                    (1, RowAt::Typed(i)) => {
                        let Some(cells) = parts.get_mut(*i) else {
                            return;
                        };
                        let s = FieldSpec {
                            id: base.with(("ledger", *i)),
                            field: Field::Ledger(*i),
                            name: "Ledger",
                            hint: "Next ledger, or Enter on empty to finish",
                        };
                        text_field(ui, cx, &s, &mut cells.ledger_text, CELL);
                    }
                    (1, RowAt::Party) => {
                        let s = FieldSpec {
                            id: base.with("party"),
                            field: Field::Party,
                            name: party_label,
                            hint: "Party: type to search",
                        };
                        party_rect = Some(text_field(ui, cx, &s, party_text, CELL).rect);
                    }
                    (1, RowAt::Engine) => cell_text(ui, &shown.ledger, true),
                    (2, _) => {
                        if !shown.ledger.is_empty() {
                            cell_text(ui, shown.side, false);
                        }
                    }
                    (3, RowAt::Typed(i)) => {
                        let Some(cells) = parts.get_mut(*i) else {
                            return;
                        };
                        // Only a line the user is on says what to type; a GST ledger's amount is
                        // the engine's, so it shows that.
                        let on_it = focused_row == Some(*i);
                        let s = FieldSpec {
                            id: base.with(("ledger-amt", *i)),
                            field: Field::LedgerAmount(*i),
                            name: "Amount",
                            hint: if on_it { "Amount" } else { "" },
                        };
                        let engine_owns =
                            cells.ledger.is_some_and(|l| is_gst_tax_ledger(masters, l));
                        let text = Some(shown.amount.clone())
                            .filter(|a| !a.is_empty() && (engine_owns || !on_it));
                        text_field_shown(ui, cx, &s, &mut cells.amount_text, CELL_NUM, text);
                    }
                    (3, RowAt::Party | RowAt::Engine) => cell_text(ui, &shown.amount, true),
                    _ => {}
                }
            },
        );
        if let Some(rect) = party_rect {
            self.shown.fields.push((party_label, rect));
        }
        self.shown.heads = VOUCHER_COLS.iter().map(|c| c.label).zip(rects).collect();
    }

    fn draw_particulars(&mut self, ui: &mut Ui, base: Id, masters: &Masters, cx: &mut Cx<'_>) {
        if self.draft.mode == InvoiceMode::AsVoucher {
            return self.draw_voucher_lines(ui, base, masters, cx);
        }
        let rates = self.particular_rates(masters);
        let focused_row = match self.focus {
            Field::Ledger(i) | Field::LedgerAmount(i) => Some(i),
            Field::Date
            | Field::Number
            | Field::ReceivedIn
            | Field::Party
            | Field::Place
            | Field::Account
            | Field::Reference
            | Field::ReferenceDate
            | Field::SupplyDate
            | Field::Accepted
            | Field::DeliveryAddress
            | Field::DeliveryState
            | Field::Delivery(_)
            | Field::Item(_)
            | Field::Qty(_)
            | Field::Billed(_)
            | Field::Rate(_)
            | Field::Discount(_)
            | Field::Amount(_)
            | Field::BillKind(_)
            | Field::BillName(_)
            | Field::BillAmount(_)
            | Field::Export(_)
            | Field::Narration => None,
        };
        // A company without GST has no GST column (round s27).
        let cols: &[Col] = if self.draft.gst_enabled {
            &PARTICULAR_COLS
        } else {
            PARTICULAR_COLS.get(..3).unwrap_or(&PARTICULAR_COLS)
        };
        let parts = &mut self.draft.particulars;
        let rects = sheet::lines(
            ui,
            cols,
            rates.len(),
            |r| focused_row == Some(r),
            |ui, r, c| {
                let (Some(gst), Some(cells)) = (rates.get(r), parts.get_mut(r)) else {
                    return;
                };
                match c {
                    0 => cell_text(ui, &r.saturating_add(1).to_string(), false),
                    1 => {
                        let s = FieldSpec {
                            id: base.with(("ledger", r)),
                            field: Field::Ledger(r),
                            name: "Ledger",
                            hint: "Ledger: type to search",
                        };
                        text_field(ui, cx, &s, &mut cells.ledger_text, CELL);
                    }
                    2 => {
                        let s = FieldSpec {
                            id: base.with(("ledger-amt", r)),
                            field: Field::LedgerAmount(r),
                            name: "Amount",
                            hint: "Amount",
                        };
                        text_field(ui, cx, &s, &mut cells.amount_text, CELL_NUM);
                    }
                    3 => cell_text(ui, gst, false),
                    _ => {}
                }
            },
        );
        self.shown.heads = cols.iter().map(|c| c.label).zip(rects).collect();
        self.draw_itc_notes(ui, masters);
    }

    /// What the user chose about input credit for each particular, one short line each, and the
    /// key to choose it while the keyboard is on a particular. Nothing for an invoice that takes
    /// no such choice, so a choice that does nothing is never offered.
    #[must_use]
    pub fn itc_notes(&self, masters: &Masters) -> Vec<String> {
        if !self.draft.takes_itc_choice() {
            return Vec::new();
        }
        let mut out = Vec::new();
        if let Some((ledger, choice)) = self.draft.item_itc_choice()
            && choice != super::ItcChoice::Master
        {
            let name = masters
                .ledgers
                .get(&ledger)
                .map_or(self.draft.account_text.as_str(), |l| l.name.as_str());
            let words = choice.words();
            out.push(crate::i18n::tf(
                "invoice.itc_ledger",
                &[("ledger", name), ("choice", words.as_str())],
            ));
        }
        for (at, row) in self.draft.particulars.iter().enumerate() {
            if self.draft.mode != InvoiceMode::Accounting || row.itc == super::ItcChoice::Master {
                continue;
            }
            let name = row
                .ledger
                .and_then(|id| masters.ledgers.get(&id))
                .map_or(row.ledger_text.as_str(), |l| l.name.as_str());
            let number = at.saturating_add(1).to_string();
            let choice = row.itc.words();
            out.push(crate::i18n::tf(
                "invoice.itc_line",
                &[
                    ("n", number.as_str()),
                    ("ledger", name),
                    ("choice", choice.as_str()),
                ],
            ));
        }
        out
    }

    fn draw_itc_notes(&self, ui: &mut Ui, masters: &Masters) {
        let t = tokens(ui);
        for text in self.itc_notes(masters) {
            ui.label(para_text(&text, crate::theme::TEXT_META, t.text_2));
        }
        let on_row = match self.draft.mode {
            InvoiceMode::Accounting => {
                matches!(self.focus, Field::Ledger(_) | Field::LedgerAmount(_))
            }
            InvoiceMode::Item => {
                self.draft.account.is_some()
                    && matches!(
                        self.focus,
                        Field::Item(_)
                            | Field::Qty(_)
                            | Field::Billed(_)
                            | Field::Rate(_)
                            | Field::Discount(_)
                            | Field::Amount(_)
                    )
            }
            InvoiceMode::AsVoucher => false,
        };
        if self.draft.takes_itc_choice() && on_row {
            let hint = crate::i18n::t("invoice.itc_hint");
            ui.label(para_text(&hint, crate::theme::TEXT_META, t.text_2));
        }
    }

    /// The tax box, with the note that says why it has no figures yet when it has none. Until the
    /// engine has answered for this exact invoice every figure is a dash, never a zero.
    fn draw_tax(&self, ui: &mut Ui, masters: &Masters) {
        let tr = &crate::i18n::current();
        let status = self.gst_status(masters);
        if let GstStatus::Computed(block) = status {
            return tax_box(ui, block, self.draft.kind);
        }
        let dash = "\u{2014}".to_owned();
        sheet::taxbox(
            ui,
            &[
                (tr.lit("Taxable value"), dash.clone()),
                (tr.lit("Round off"), dash.clone()),
            ],
            Some(&Total {
                label: &total_label(self.draft.kind, tr),
                value: &dash,
                tag: None,
                bad: false,
            }),
        );
        ui.add_space(8.0);
        match status {
            GstStatus::Incomplete(why) => {
                if !self.draft.is_blank() {
                    note(ui, NoteKind::Info, &tax_after_complete(tr, &why));
                }
            }
            GstStatus::NotComputedYet => {
                note(ui, NoteKind::Info, &tr.t("invoice.tax_not_computed"));
            }
            GstStatus::Unsupported(_) if !self.missing_tax.heads().is_empty() => {
                note(ui, NoteKind::Warn, &self.missing_tax.text(tr, masters));
            }
            GstStatus::Unsupported(u) => {
                note(
                    ui,
                    NoteKind::Warn,
                    &tr.tf(
                        "invoice.not_supported",
                        &[("what", &u.what), ("reason", &u.reason)],
                    ),
                );
            }
            GstStatus::Failed(m) => {
                note(
                    ui,
                    NoteKind::Bad,
                    &tr.tf("invoice.engine_failed", &[("message", m)]),
                );
            }
            GstStatus::Computed(_) => {}
        }
    }

    /// The note under the narration that says which tax applies and where the rates come from,
    /// built from the engine's own heads and the states on screen.
    fn place_note(
        &self,
        masters: &Masters,
        block: &GstBlock,
    ) -> Option<(String, &'static str, String)> {
        if self.zero_rated == Some(ZeroRatedParty::Overseas) || block.stored.is_none() {
            return None;
        }
        let place = super::parse_place(&self.draft.place_text).ok()?;
        let supplier = self
            .draft
            .supply_party(masters, self.fy)
            .and_then(|d| d.state);
        let heads: Vec<&str> = block.heads.iter().map(|h| h.head.as_str()).collect();
        place_note_parts(
            self.draft.caption_kind(),
            &heads,
            place,
            // The State of the GSTIN chosen, in a company with several (round s110).
            self.draft.registration.state().unwrap_or(self.home_state),
            supplier,
            &block.pack_version,
        )
    }

    /// The voucher a computed answer belongs to, with the engine's accounting lines on it: what
    /// the balance line asks the engine about.
    pub(super) fn computed_voucher(&self, masters: &Masters) -> Option<Voucher> {
        let voucher = self.draft.build_voucher(masters, self.fy).ok()?;
        let bills = self.draft.party_bills(masters).ok()?;
        match self.answer_for(&voucher, &bills) {
            Some(GstResult::Computed(block)) => Some(with_engine_lines(voucher, block)),
            Some(GstResult::Unsupported(_) | GstResult::Failed(_)) | None => None,
        }
    }

    /// The ledger whose balance the line under the narration shows: the Party A/c name's, which
    /// on a cash sale is the cash or bank ledger it is received in, not the buyer of Party
    /// Details (round s55: "the account balance of the party ledger just below the Party A/c
    /// name field", <https://help.tallysolutions.com/f12-configurations-in-txns/>, and "Select
    /// Cash or Bank for cash sales", <https://help.tallysolutions.com/sales-of-goods-services/>,
    /// both read 2026-12-08).
    pub(super) fn balance_ledger(&self) -> Option<LedgerId> {
        self.draft.received_in.or(self.draft.party)
    }

    /// Whether the balance line may be asked for and shown: always on a new invoice; on an
    /// alteration only once the opened draft was checked to give the stored invoice back (round
    /// s56). While the check runs, or when it refuses the alteration, an "after saving" figure
    /// would be for an invoice that cannot be saved (the sample's SI/0372 showed 1,41,600.00 Dr
    /// after saving against 1,20,000.00 Dr now, untouched).
    pub(super) fn balance_checked(&self) -> bool {
        self.alteration
            .as_ref()
            .is_none_or(|a| matches!(a.faithful, Some(Ok(()))))
    }

    /// The line under the narration: the party's balance now and after saving, the engine's.
    fn balance_line(&self, ui: &mut Ui, masters: &Masters) {
        let t = tokens(ui);
        let (Some(party), Some(voucher)) = (self.balance_ledger(), self.computed_voucher(masters))
        else {
            return;
        };
        if !self.balance_checked() {
            return;
        }
        let name = masters.ledgers.get(&party).map_or("", |l| l.name.as_str());
        match self.extras.balance_for(party, &voucher) {
            Some(BalanceShown::Change(change)) => {
                ui.label(para_text(
                    &crate::i18n::tf(
                        "invoice.balance_now_after",
                        &[
                            ("name", name),
                            ("now", &balance_text(change.now)),
                            ("after", &balance_text(change.after)),
                        ],
                    ),
                    crate::theme::TEXT_META,
                    t.text_2,
                ));
            }
            Some(BalanceShown::Missing(why)) => {
                ui.label(para_text(
                    &crate::i18n::tf(
                        "invoice.balance_not_shown",
                        &[("name", name), ("why", &why.clone())],
                    ),
                    crate::theme::TEXT_META,
                    t.text_2,
                ));
            }
            None => {}
        }
    }

    /// The red note over the foot of a locked invoice (index.html:1449): "1 thing to fix before
    /// saving" and the thing.
    fn lock_note(&self, left: &mut Ui) {
        if let Some((date, lock)) = self.locked_on() {
            crate::ui::note::note_with_icon(left, NoteKind::Bad, Icon::Alert, |ui, ink| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    egui::RichText::new(crate::i18n::t("invoice.one_thing_to_fix"))
                        .font(crate::ui::bold_font(ui, crate::theme::TEXT_META))
                        .color(ink),
                );
                ui.label(para_text(
                    &crate::i18n::tf(
                        "invoice.lock_fix",
                        &[("date", &format::date(date)), ("lock", &format::date(lock))],
                    ),
                    crate::theme::TEXT_META,
                    ink,
                ));
            });
        }
    }

    /// The foot: narration, the notices and line problems on the left; the tax box on the right.
    #[allow(
        clippy::too_many_lines,
        reason = "one drawing pass of the screen, a line for each part of it"
    )]
    fn draw_foot(
        &mut self,
        ui: &mut Ui,
        base: Id,
        masters: &Masters,
        cx: &mut Cx<'_>,
        clicks: &mut Option<Click>,
    ) {
        let tr = &crate::i18n::current();
        let lines = self.lines_shown(masters);
        let kind = self.draft.kind;
        // Accounting and as voucher have no per-line checks to show; item mode does.
        let accounting = self.draft.mode != InvoiceMode::Item;
        let recall = self
            .last_narration
            .as_ref()
            .is_some_and(|(p, n)| *p == self.draft.party && n.is_some());
        let mut narration = None;
        sheet::foot(ui, |left, right| {
            sheet::fld(
                left,
                left.available_width(),
                4,
                |ui| match kind {
                    // The mock's purchase and notes caption it with the bare word
                    // (index.html:2003); Alt+R still recalls on them.
                    InvoiceKind::Purchase | InvoiceKind::CreditNote | InvoiceKind::DebitNote => {
                        sheet::caption(ui, &crate::i18n::lit("Narration"), None);
                    }
                    InvoiceKind::Sales => {
                        let t = tokens(ui);
                        // In a narrow window the hint wraps rather than run under the totals.
                        let flow = if ui.available_width() < NARRATION_HINT_W {
                            egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true)
                        } else {
                            egui::Layout::left_to_right(egui::Align::Center)
                        };
                        let line = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
                        ui.allocate_ui_with_layout(line, flow, |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(para_text(
                                &crate::i18n::lit("Narration"),
                                crate::theme::TEXT_META,
                                t.text_2,
                            ));
                            crate::ui::keycap::keycap(ui, "Alt+R");
                            let hint = if recall {
                                &crate::i18n::lit("recalls the last one for this party")
                            } else {
                                &crate::i18n::lit("recalls the last one for this party (none yet)")
                            };
                            ui.label(para_text(
                                &crate::i18n::lit(hint),
                                crate::theme::TEXT_META,
                                t.text_3,
                            ));
                        });
                    }
                },
                |ui| {
                    let s = FieldSpec {
                        id: base.with("narration"),
                        field: Field::Narration,
                        name: "Narration",
                        hint: "",
                    };
                    narration = Some(text_field(ui, cx, &s, &mut self.draft.narration, BOXED).rect);
                },
            );
            self.lock_note(left);
            if let Some(text) = crate::screens::entry_status::meaning(tr, self.draft.status) {
                note(left, NoteKind::Info, &text);
            }
            match &self.notice {
                Some(Notice::Error(s)) => error_box(left, &format::sentence(s)),
                Some(Notice::Info(s)) if !crate::screens::wire::said_by_the_notice(s) => {
                    note(left, NoteKind::Info, s);
                }
                Some(Notice::Info(_)) | None => {}
            }
            // Where each rate the engine gave came from (round s25, the `price` module).
            if let Some(text) = self.rate_source_text(masters) {
                sheet::hint(left, &text);
            }
            if !accounting {
                for line in lines.iter().filter(|line| !line.focused) {
                    if let Some(problem) = &line.problem {
                        note(left, NoteKind::Warn, problem);
                    }
                }
            }
            match kind {
                InvoiceKind::Sales => {
                    if let GstStatus::Computed(block) = self.gst_status(masters)
                        && let Some((lead, bold, rest)) = self.place_note(masters, block)
                    {
                        info_note(left, &lead, &tr.lit(bold), &rest);
                    }
                    self.balance_line(left, masters);
                }
                // The mock's purchase says how lines are checked (index.html:2005, with "Save"
                // for its "Accept": that word belongs to the bill reader); a note has no line.
                InvoiceKind::Purchase => sheet::hint(left, &tr.lit(PURCHASE_META)),
                InvoiceKind::CreditNote | InvoiceKind::DebitNote => {
                    self.draw_invoiced_line(left, masters);
                }
            }
            self.tax_card.draw(left, tr, &mut self.draft.paid_back);
            self.draw_tax(right, masters);
        });
        self.shown.narration = narration;
        if self.confirming_save {
            save_bar(ui, clicks, &self.save_title());
        }
    }

    /// The mode list (Ctrl+H): a card under the mode button (or under the head's right edge when
    /// the voucher has no mode button), one row per mode with the current highlighted row.
    /// Returns the mode a click picked.
    fn draw_mode_list(&mut self, ui: &Ui, base: Id, button: Option<Rect>) -> Option<InvoiceMode> {
        let tr = &crate::i18n::current();
        let at = self.mode_list?;
        let choices = self.mode_choices();
        let anchor = button.or_else(|| {
            self.shown.sheet.map(|sheet| {
                Rect::from_min_size(
                    egui::pos2(sheet.right() - 360.0, sheet.top() - 8.0),
                    egui::vec2(360.0, 0.0),
                )
            })
        })?;
        let labels: Vec<String> = choices
            .iter()
            .map(|m| format!("{}   {}", mode_name(*m), mode_blurb(*m)))
            .collect();
        let (rect, clicked) = sheet::type_ahead(
            ui,
            base.with("modes"),
            anchor,
            &tr.lit("Change mode"),
            &labels,
            at,
        );
        self.shown.picker = Some(rect);
        clicked.and_then(|j| choices.get(j).copied())
    }

    /// The note's "Invoiced on ..." line with the engine tag, when the engine has found the
    /// invoice.
    fn draw_invoiced_line(&self, ui: &mut Ui, masters: &Masters) {
        let Some(text) = self.invoiced_line(masters) else {
            return;
        };
        let t = tokens(ui);
        let label = para_text(&text, crate::theme::TEXT_META, t.text_2);
        // A long line (several items on the invoice) wraps; the tag then goes under it, not into
        // the sliver of width the wrapped text leaves.
        let tag = 64.0;
        let long = ui
            .painter()
            .layout_no_wrap(
                text,
                egui::FontId::proportional(crate::theme::TEXT_META),
                t.text_2,
            )
            .size()
            .x;
        if long + tag > ui.available_width() {
            ui.vertical(|ui| {
                ui.label(label);
                prov(ui, ProvKind::Engine);
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(label);
                prov(ui, ProvKind::Engine);
            });
        }
    }

    /// The question the save bar asks: "Save SI/0418?" with the number the engine will give, or
    /// "Save this invoice?" when it has none to give.
    fn save_title(&self) -> String {
        // A number typed over the prefilled one is the one saved (round s40).
        match &self
            .draft
            .typed_number()
            .or_else(|| self.extras.number.clone())
        {
            Some(n) => crate::i18n::tf("invoice.save_number", &[("n", n)]),
            None => crate::i18n::t("invoice.save_this"),
        }
    }

    /// The words above the bill references: what to type, or why there are none. An invoice
    /// priced in a foreign currency takes each bill in that currency (s26).
    fn draw_more_help(&self, ui: &mut Ui, bill_wise: bool) {
        let t = tokens(ui);
        let text = if bill_wise {
            "invoice.bill_refs_help"
        } else if self.draft.party.is_some() {
            "invoice.bill_refs_none"
        } else {
            "invoice.bill_refs_choose_party"
        };
        let foreign = self
            .draft
            .rows
            .iter()
            .any(|r| crate::screens::voucher_entry::is_foreign_amount(&r.rate_text));
        ui.vertical(|ui| {
            ui.label(para_text(&crate::i18n::t(text), TEXT_BODY, t.text_2));
            if bill_wise && foreign {
                ui.label(para_text(
                    &crate::i18n::t("invoice.bill_refs_forex"),
                    TEXT_BODY,
                    t.text_2,
                ));
            }
        });
    }

    /// The More details panel: the bill references of the party line (TallyPrime's Bill-wise
    /// Details, <https://help.tallysolutions.com/advances-received/>, read 2026-11-25). A party
    /// that does not track bills has none to enter.
    fn draw_more(&mut self, ui: &mut Ui, base: Id, masters: &Masters, cx: &mut Cx<'_>) {
        let bill_wise = self.draft.takes_bills(masters);
        let rows = if bill_wise { self.draft.bills.len() } else { 0 };
        sheet::head(ui, |ui, total| {
            sheet::head_row(ui, |ui| self.draw_more_help(ui, bill_wise));
            for i in 0..rows {
                let Some(row) = self.draft.bills.get_mut(i) else {
                    continue;
                };
                sheet::head_row(ui, |ui| {
                    let kind_spec = FieldSpec {
                        id: base.with(("bill-kind", i)),
                        field: Field::BillKind(i),
                        name: "Bill type",
                        hint: "New Ref",
                    };
                    sheet::fld(
                        ui,
                        total,
                        1,
                        |ui| sheet::caption(ui, &crate::i18n::lit("Type"), None),
                        |ui| {
                            text_field(ui, cx, &kind_spec, &mut row.kind_text, BOXED);
                        },
                    );
                    let name_spec = FieldSpec {
                        id: base.with(("bill-name", i)),
                        field: Field::BillName(i),
                        name: "Bill name",
                        hint: "voucher number",
                    };
                    sheet::fld(
                        ui,
                        total,
                        2,
                        |ui| sheet::caption(ui, &crate::i18n::lit("Name"), None),
                        |ui| {
                            text_field(ui, cx, &name_spec, &mut row.name, BOXED);
                        },
                    );
                    let amount_spec = FieldSpec {
                        id: base.with(("bill-amount", i)),
                        field: Field::BillAmount(i),
                        name: "Bill amount",
                        hint: "the rest",
                    };
                    sheet::fld(
                        ui,
                        total,
                        1,
                        |ui| sheet::caption(ui, &crate::i18n::lit("Amount"), None),
                        |ui| {
                            text_field(ui, cx, &amount_spec, &mut row.amount_text, BOXED_NUM);
                        },
                    );
                });
            }
            if self.draft.takes_acceptance() {
                sheet::head_row(ui, |ui| self.draw_accepted(ui, base, total, cx));
            }
            if self.draft.takes_delivery() {
                sheet::head_row(ui, |ui| self.draw_delivery(ui, base, total, cx));
                sheet::head_row(ui, |ui| self.draw_delivery_parts(ui, base, total, cx));
            }
        });
    }

    /// The day a purchase bill was accepted, in More details (round s110, `acceptance`).
    fn draw_accepted(&mut self, ui: &mut Ui, base: Id, total: f32, cx: &mut Cx<'_>) {
        let tr = crate::i18n::current();
        let spec = FieldSpec {
            id: base.with("accepted"),
            field: Field::Accepted,
            name: "Accepted on",
            hint: "the invoice date",
        };
        sheet::fld(
            ui,
            total,
            1,
            |ui| sheet::caption(ui, &crate::i18n::lit("Accepted on"), None),
            |ui| {
                text_field(ui, cx, &spec, &mut self.draft.acceptance_text, BOXED);
                sheet::hint(ui, &tr.t("invoice.accepted.hint"));
            },
        );
    }

    /// The address of delivery of a sale and its State, in More details (round s111, `delivery`).
    fn draw_delivery(&mut self, ui: &mut Ui, base: Id, total: f32, cx: &mut Cx<'_>) {
        let tr = crate::i18n::current();
        let address = FieldSpec {
            id: base.with("delivery-address"),
            field: Field::DeliveryAddress,
            name: "Address of delivery",
            hint: "the buyer's address",
        };
        sheet::fld(
            ui,
            total,
            3,
            |ui| sheet::caption(ui, &tr.lit("Address of delivery"), None),
            |ui| {
                text_field(ui, cx, &address, &mut self.draft.delivery.address, BOXED);
                sheet::hint(ui, &tr.t("invoice.delivery.hint"));
            },
        );
        let state = FieldSpec {
            id: base.with("delivery-state"),
            field: Field::DeliveryState,
            name: "State of delivery",
            hint: "state code or name",
        };
        sheet::fld(
            ui,
            total,
            1,
            |ui| sheet::caption(ui, &tr.lit("State of delivery"), None),
            |ui| {
                text_field(ui, cx, &state, &mut self.draft.delivery.state_text, BOXED);
            },
        );
    }

    /// The particulars of the address of delivery that an e-invoice asks for besides, in More details
    /// (round s111, `delivery`).
    fn draw_delivery_parts(&mut self, ui: &mut Ui, base: Id, total: f32, cx: &mut Cx<'_>) {
        let tr = crate::i18n::current();
        for part in DeliveryPart::ALL {
            let (name, hint) = part.words();
            let spec = FieldSpec {
                id: base.with(("delivery", part)),
                field: Field::Delivery(part),
                name,
                hint,
            };
            sheet::fld(
                ui,
                total,
                1,
                |ui| sheet::caption(ui, &tr.lit(name), None),
                |ui| {
                    let text = self.draft.delivery.part_mut(part);
                    text_field(ui, cx, &spec, text, BOXED);
                    if part == DeliveryPart::Name {
                        sheet::hint(ui, &tr.t("invoice.delivery.einvoice_hint"));
                    }
                },
            );
        }
    }

    /// Reads this frame's keys and runs them. Returns whether any key came in, and whether one
    /// asked to close the screen.
    fn run_keys(&mut self, ui: &Ui, masters: &Masters, labels: &[String]) -> (bool, bool) {
        let escape_wanted = self.confirm_discard
            || self.mode_list.is_some()
            || self.confirming_save
            || self.searching()
            || self.on_empty_later_line()
            || !self.untouched();
        let prompt = Prompt {
            discard: self.confirm_discard,
            save: self.confirming_save,
            modes: self.mode_list.is_some(),
        };
        let keys = read_keys(ui, &self.keymap, !labels.is_empty(), escape_wanted, prompt);
        let mut pop = false;
        for cmd in &keys {
            if matches!(
                self.handle_key(masters, *cmd, labels.len()),
                ScreenAction::Pop
            ) {
                pop = true;
            }
        }
        (!keys.is_empty(), pop)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one sheet drawn top to bottom; splitting would only pass the same borrows around"
    )]
    fn draw(&mut self, ui: &mut Ui, masters: &Masters) -> ScreenAction {
        let tr = &crate::i18n::current();
        self.read_zero_rated(masters);
        self.shown = Shown::default();
        let base = ui.scope_id().with("item-invoice");
        // While a save is out the form stays on screen but takes no keys.
        let busy = self.posting.is_some();
        let mut labels = self.list_rows(masters);
        // Read before the question takes its keys, so the letter that answers it is not typed
        // into the field under it.
        let asking_tax = self.missing_tax.asking();
        self.draw_missing_tax_question(ui, masters);
        let (any_key, pop) = if busy || asking_tax || self.alloc.is_some() || self.cost.is_some() {
            (false, false)
        } else {
            if !self.confirm_discard && !self.confirming_save && self.mode_list.is_none() {
                self.read_party_key(ui, masters);
            }
            self.run_keys(ui, masters, &labels)
        };
        let mut action = if pop {
            ScreenAction::Pop
        } else {
            ScreenAction::Stay
        };
        if self.confirm_discard {
            let answer = crate::ui::ask::ask_discard(ui, tr);
            if (answer.yes || answer.no) && self.answer_discard(answer.yes) {
                action = ScreenAction::Pop;
            }
        }
        if any_key {
            labels = self.list_rows(masters);
        }

        let mut clicks: Option<Click> = None;
        let mut mode_anchor: Option<Rect> = None;
        // The bill photo screen needs the assistant (`crate::release`): no button, no Ctrl+Alt+O.
        let mut bill_photo = !busy
            && crate::release::has(ledgerly_api::AiFeature::BillReading)
            && self.draft.kind == InvoiceKind::Purchase
            && !self.confirm_discard
            && !self.confirming_save
            && self.mode_list.is_none()
            && super::keys::consume_ctrl_alt_o(ui);
        let locked = self.locked_on();
        let subtitle = self.subtitle(tr).unwrap_or_default();
        let is_note = matches!(
            self.draft.kind,
            InvoiceKind::CreditNote | InvoiceKind::DebitNote
        );
        let mode_label = match (is_note, self.draft.mode) {
            (false, InvoiceMode::Item) => tr.lit("Item invoice"),
            (false, InvoiceMode::Accounting) => tr.lit("Accounting invoice"),
            (true, InvoiceMode::Item) => tr.lit("Item mode"),
            (true, InvoiceMode::Accounting) => tr.lit("Accounting mode"),
            (_, InvoiceMode::AsVoucher) => tr.lit("As voucher"),
        };
        let (title, number) = self.heading(tr);
        let save_key = self.keymap.shortcut_label(crate::keymap::Action::Save);
        let gate = if locked.is_none() && !busy && self.save_enabled(masters) {
            self.extras.gate.shown().clone()
        } else {
            match self.extras.gate.shown() {
                shut @ Gate::Shut(_) => shut.clone(),
                Gate::Open => Gate::Shut(String::new()),
            }
        };
        // The head's buttons wait with the sheet while "Discard?" is asked.
        ui.add_enabled_ui(!self.confirm_discard, |ui| {
            page_head_numbered(
                ui,
                &title,
                number.as_deref(),
                Some(subtitle.as_str()),
                |ui| {
                    let saved =
                        crate::screens::save_gate::save_button(ui, &gate, save_key.as_deref());
                    if saved {
                        clicks = Some(Click::Save);
                    }
                    // The head lays buttons out right to left. A sale: More details sits left of
                    // Save and the mode button left of that (index.html:1308). A purchase has "Bill
                    // photo Ctrl+Alt+O" there (index.html:2182); a note has Save alone (index.html:2027).
                    match self.draft.kind {
                        InvoiceKind::Sales => {
                            if button(
                                ui,
                                &tr.lit("More details"),
                                Some("Ctrl+I"),
                                ButtonKind::Secondary,
                            )
                            .clicked()
                            {
                                clicks = Some(Click::More);
                            }
                            // The mode stays in alteration (mock `sales-invoice.alter` has no mode
                            // button).
                            if self.alteration.is_none() {
                                let mode_button =
                                    button(ui, &mode_label, Some("Ctrl+H"), ButtonKind::Secondary);
                                mode_anchor = Some(mode_button.rect);
                                if mode_button.clicked() {
                                    clicks = Some(Click::ChangeMode);
                                }
                            }
                        }
                        InvoiceKind::Purchase
                            if crate::release::has(ledgerly_api::AiFeature::BillReading) =>
                        {
                            if button(
                                ui,
                                &tr.lit("Bill photo"),
                                Some("Ctrl+Alt+O"),
                                ButtonKind::Secondary,
                            )
                            .clicked()
                            {
                                clicks = Some(Click::BillPhoto);
                            }
                        }
                        InvoiceKind::Purchase
                        | InvoiceKind::CreditNote
                        | InvoiceKind::DebitNote => {}
                    }
                },
            );
        });

        let mut events = Vec::new();
        let mut anchor = None;
        let enabled = !self.confirm_discard
            && self.mode_list.is_none()
            && self.alloc.is_none()
            && self.cost.is_none()
            && !asking_tax
            && !busy;
        let (focus, pick) = (self.focus, self.pick_index);
        let want = (self.focus_pending && self.alloc.is_none() && self.cost.is_none())
            .then_some(self.focus);
        ui.add_enabled_ui(enabled, |ui| {
            let mut cx = Cx {
                want,
                focus,
                events: &mut events,
                anchor: &mut anchor,
            };
            // The sheet scrolls when it is taller than the window (the mock scrolls its page), so
            // the save bar at its foot is never cut off.
            let drawn = sheet::scroll(ui, sheet::ITEMS_MIN_WIDTH, |ui| {
                sheet::sheet(ui, |ui| {
                    if let Some((date, lock)) = locked {
                        let (left, top, width) =
                            (ui.cursor().min.x, ui.cursor().min.y, ui.available_width());
                        sheet::lock_bar(
                            ui,
                            &tr.t("invoice.lock_bar_title"),
                            &tr.tf(
                                "invoice.locked_before",
                                &[("date", &format::date(date)), ("lock", &format::date(lock))],
                            ),
                            "F2",
                            &tr.t("invoice.locked_change_date"),
                        );
                        let bottom = ui.cursor().min.y;
                        self.shown.lock_bar = Some(Rect::from_min_max(
                            egui::pos2(left, top),
                            egui::pos2(left + width, bottom),
                        ));
                    }
                    self.draw_bill_lines(ui);
                    self.draw_head(ui, base, masters, &mut cx);
                    self.draw_party_registration(ui, masters);
                    self.draw_tracking(ui, masters);
                    self.draw_order(ui, masters);
                    self.draw_price_level(ui, masters);
                    self.draft
                        .registration
                        .row(ui, "invoice-gstin", &tr.t("gstin_choice.hint"));
                    self.draw_own_supply(ui, masters);
                    self.draw_ecommerce(ui, masters);
                    self.draw_customer_debit(ui, masters);
                    self.draw_tax_ledgers(ui, masters);
                    self.draw_missing_tax(ui, masters);
                    self.draw_lines(ui, base, masters, &mut cx);
                    if self.more_open {
                        self.draw_more(ui, base, masters, &mut cx);
                    }
                    self.draw_foot(ui, base, masters, &mut cx, &mut clicks);
                })
            })
            .inner;
            self.shown.sheet = Some(drawn.response.rect);
        });
        // No list stays drawn under a question (UX review F-07: close every popup before a
        // modal opens).
        // Nor over the reason a save was refused, until something is typed or Down is pressed.
        let hides_reason =
            matches!(self.notice, Some(Notice::Error(_))) && !self.searching() && pick == 0;
        if let Some(anchor) = anchor
            && !labels.is_empty()
            && !hides_reason
            && !asking_tax
            && !self.confirm_discard
        {
            let (rect, clicked) = sheet::type_ahead(
                ui,
                base.with("list"),
                anchor,
                &list_caption(focus, tr),
                &labels,
                pick,
            );
            self.shown.picker = Some(rect);
            if let Some(j) = clicked {
                events.push(UiEvent::Pick(j));
            }
        }
        self.focus_pending &= self.alloc.is_some() || self.cost.is_some();
        self.keyboard_on = events.iter().find_map(|e| match e {
            UiEvent::Focus(field) => Some(*field),
            UiEvent::Typed(_) | UiEvent::Submit { .. } | UiEvent::Pick(_) => None,
        });
        let listed = self.draw_mode_list(ui, base, mode_anchor);
        if let Some(mode) = listed {
            self.choose_mode(mode);
        }

        self.apply_events(masters, events);
        match clicks {
            Some(Click::Cancel) => self.confirming_save = false,
            Some(Click::Save) => self.save(masters),
            Some(Click::ChangeMode) => self.open_mode_list(),
            Some(Click::More) => self.toggle_more(masters),
            Some(Click::BillPhoto) => bill_photo = true,
            None => {}
        }
        self.draw_allocation(ui, masters);
        self.draw_cost(ui, masters);
        if any_key || self.focus_pending {
            ui.ctx().request_repaint();
        }
        if let Some(form) = self.take_party_form() {
            return ScreenAction::Push(form);
        }
        if bill_photo {
            return ScreenAction::Push(Box::new(
                crate::screens::purchase_bill::PurchaseBillScreen::default(),
            ));
        }
        action
    }
}

/// The red box for an error (the mock's `errNote`): an alert icon, then the message. A message of
/// several lines is a heading ("2 things to fix before saving", in bold) and one line each.
fn error_box(ui: &mut Ui, message: &str) {
    crate::ui::note::note_with_icon(ui, NoteKind::Bad, Icon::Alert, |ui, ink| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let many = message.lines().count() > 1;
        for (i, line) in message.lines().enumerate() {
            if many && i == 0 {
                ui.label(
                    egui::RichText::new(line)
                        .font(crate::ui::bold_font(ui, crate::theme::TEXT_META))
                        .color(ink),
                );
            } else {
                ui.label(para_text(line, crate::theme::TEXT_META, ink));
            }
        }
    });
}

/// Where parts of the screen were drawn in the last frame, for layout tests.
#[derive(Debug, Clone, Default)]
pub(super) struct Shown {
    /// The narration field.
    pub(super) narration: Option<Rect>,
    /// The open type-ahead list.
    pub(super) picker: Option<Rect>,
    /// The header fields by caption.
    pub(super) fields: Vec<(&'static str, Rect)>,
    /// The line table's headings in drawing order.
    pub(super) heads: Vec<(&'static str, Rect)>,
    /// The period-lock bar at the top of the sheet.
    pub(super) lock_bar: Option<Rect>,
    /// The voucher sheet card.
    pub(super) sheet: Option<Rect>,
}

impl ItemInvoiceScreen {
    /// Where the narration field was drawn in the last frame; `None` before the first frame.
    #[must_use]
    pub fn narration_rect(&self) -> Option<Rect> {
        self.shown.narration
    }

    /// Where the open type-ahead list was drawn in the last frame; `None` when none was open.
    #[must_use]
    pub fn picker_rect(&self) -> Option<Rect> {
        self.shown.picker
    }

    /// Where the header field captioned `name` was drawn in the last frame.
    #[must_use]
    pub fn field_rect(&self, name: &str) -> Option<Rect> {
        self.shown
            .fields
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, r)| *r)
    }

    /// The "Applicable for Reverse Charge" readout of a purchase's head, as (answer, where from):
    /// ("Yes", "· from GTA freight") when a line's ledger or item marks it, ("Yes" or "No",
    /// "· set for this purchase") once F12 set it. `None` when the field is not shown: not a
    /// purchase, or nothing marks it and F12 was not pressed.
    #[must_use]
    pub fn reverse_charge_readout(&self, masters: &Masters) -> Option<(String, String)> {
        let purchase = match self.draft.kind {
            InvoiceKind::Purchase => true,
            InvoiceKind::Sales | InvoiceKind::CreditNote | InvoiceKind::DebitNote => false,
        };
        match (purchase, self.draft.reverse_charge) {
            (false, _) => None,
            (true, Some(_)) => Some(rc_readout(self.draft.is_reverse_charge(masters), None)),
            (true, None) => self
                .draft
                .reverse_charge_source(masters)
                .map(|source| rc_readout(true, Some(&source))),
        }
    }

    /// The line table's headings and where each was drawn in the last frame, left to right.
    #[must_use]
    pub fn heading_rects(&self) -> Vec<(&'static str, Rect)> {
        self.shown.heads.clone()
    }

    /// Where the period-lock bar was drawn in the last frame; `None` when the date is not locked.
    #[must_use]
    pub fn lock_bar_rect(&self) -> Option<Rect> {
        self.shown.lock_bar
    }

    /// Where the voucher sheet card was drawn in the last frame.
    #[must_use]
    pub fn sheet_rect(&self) -> Option<Rect> {
        self.shown.sheet
    }
}

impl ItemInvoiceScreen {
    /// The key bar of a purchase being entered (index.html:2013 and :2041).
    fn purchase_keys(&self, tr: &Tr) -> Vec<KeyHint> {
        let mut hints = vec![
            KeyHint::new("Enter", tr.lit("Next field")),
            KeyHint::new("Alt+C", tr.lit("Create master")),
        ];
        // Reverse charge is a GST rule: a company without GST is not offered it (s27).
        if self.draft.gst_enabled {
            hints.push(KeyHint::new("F12", tr.lit("Reverse charge")));
        }
        // Input credit of a line or of the purchase ledger (round s92): only where the
        // engine reads the choice.
        if self.draft.takes_itc_choice() {
            hints.push(KeyHint::new("Alt+I", tr.t("invoice.itc_key")));
        }
        if crate::release::has(ledgerly_api::AiFeature::BillReading) {
            hints.push(KeyHint::new("Ctrl+Alt+O", tr.lit("Read a bill")));
        }
        hints.extend(self.mark_hints(tr));
        hints.push(KeyHint::new("Ctrl+A", tr.lit("Save")));
        hints.push(KeyHint::new("Esc", tr.lit("Back")));
        hints
    }
}

impl Screen for ItemInvoiceScreen {
    fn enters_vouchers(&self) -> bool {
        true
    }

    fn key_bar_name(&self, tr: &Tr) -> String {
        match &self.on_top {
            Some(form) => form.key_bar_name(tr),
            // index.html:2148: while the save is asked, the key bar names the question.
            None if self.confirming_save => tr.t("invoice.confirm_save_bar"),
            None => self.page_title(tr),
        }
    }

    fn title(&self, tr: &Tr) -> String {
        if let Some(a) = &self.alteration {
            // Mock `sales-invoice.alter`: "Sales alteration SI/0412", named by the type.
            return tr.tf(
                "voucher.alter.title",
                &[
                    ("type", &tr.lit(&self.type_name)),
                    ("number", a.stored.number.as_deref().unwrap_or_default()),
                ],
            );
        }
        match self.draft.kind {
            InvoiceKind::Sales => {
                tr.tf("invoice.title_sales", &[("name", &tr.lit(&self.type_name))])
            }
            InvoiceKind::Purchase | InvoiceKind::CreditNote | InvoiceKind::DebitNote => {
                tr.lit(&self.type_name)
            }
        }
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        let at = self.mode_list?;
        self.mode_choices().get(at).map(|m| mode_name(*m))
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        if let Some(saved) = self.entry_print.subtitle() {
            return Some(saved.to_owned());
        }
        if let Some(a) = &self.alteration {
            return Some(tr.tf(
                "voucher.alter.subtitle",
                &[("date", &format_entry_date(a.stored.date))],
            ));
        }
        let note = match self.draft.kind {
            InvoiceKind::Sales | InvoiceKind::Purchase => None,
            InvoiceKind::CreditNote => Some(tr.lit("Credit note")),
            InvoiceKind::DebitNote => Some(tr.lit("Debit note")),
        };
        let gst = self.draft.gst_enabled;
        let text = match (note, self.draft.mode) {
            (None, InvoiceMode::Item) if self.draft.kind == InvoiceKind::Purchase => {
                tr.lit(if gst {
                    PURCHASE_SUBTITLE
                } else {
                    PLAIN_PURCHASE_SUBTITLE
                })
            }
            (None, InvoiceMode::Item) => tr.lit(if gst { SUBTITLE } else { PLAIN_SUBTITLE }),
            (None, InvoiceMode::Accounting) => tr.lit(if gst {
                ACCOUNTING_SUBTITLE
            } else {
                PLAIN_ACCOUNTING_SUBTITLE
            }),
            (_, InvoiceMode::AsVoucher) => tr.lit(if gst {
                AS_VOUCHER_SUBTITLE
            } else {
                PLAIN_AS_VOUCHER_SUBTITLE
            }),
            (Some(_), InvoiceMode::Item) => match self.draft.kind {
                InvoiceKind::DebitNote if self.draft.customer_debit() => {
                    tr.t("invoice.customer_debit.subtitle")
                }
                InvoiceKind::DebitNote => tr.lit(DEBIT_NOTE_SUBTITLE),
                InvoiceKind::CreditNote | InvoiceKind::Sales | InvoiceKind::Purchase => {
                    tr.lit(CREDIT_NOTE_SUBTITLE)
                }
            },
            (Some(name), InvoiceMode::Accounting) => {
                tr.tf("invoice.subtitle_note_accounting", &[("name", &name)])
            }
        };
        Some(text)
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        if self.entry_print.preview().is_some() {
            // index.html:2272: the preview's key bar.
            return vec![
                KeyHint::new("P", tr.lit("Print")),
                KeyHint::new("Ctrl+P", tr.lit("Save as PDF")),
                KeyHint::new("Esc", tr.lit("Close")),
            ];
        }
        if let Some(form) = &self.on_top {
            return form.keys(tr);
        }
        if self.confirm_discard {
            return vec![
                KeyHint::new("Y", tr.t("invoice.discard")),
                KeyHint::new("N", tr.t("invoice.keep_editing")),
            ];
        }
        if self.confirming_save {
            return vec![
                // index.html:2148: Enter "Yes", Esc "No".
                KeyHint::new("Enter", tr.t("invoice.yes")),
                KeyHint::new("Esc", tr.t("invoice.no")),
            ];
        }
        if self.mode_list.is_some() {
            return vec![
                KeyHint::new("\u{2191} \u{2193}", tr.lit("Choose")),
                KeyHint::new("Enter", tr.lit("Pick")),
                KeyHint::new("Esc", tr.lit("Close")),
            ];
        }
        match self.draft.kind {
            // Mock `sales-invoice.alter`: Enter, Shift+Enter, Ctrl+D, Ctrl+A and Esc.
            InvoiceKind::Sales if self.alteration.is_some() => vec![
                KeyHint::new("Enter", tr.lit("Next field")),
                KeyHint::new("Shift+Enter", tr.lit("Previous")),
                KeyHint::new("Ctrl+D", tr.t("voucher.key.delete_line")),
            ]
            .into_iter()
            .chain(self.mark_hints(tr))
            .chain([
                KeyHint::new("Ctrl+A", tr.lit("Save")),
                KeyHint::new("Esc", tr.lit("Back")),
            ])
            .collect(),
            InvoiceKind::Sales => vec![
                KeyHint::new("Enter", tr.lit("Next field")),
                KeyHint::new("Shift+Enter", tr.lit("Previous")),
                KeyHint::new("\u{2191} \u{2193}", tr.lit("List")),
                KeyHint::new("Alt+C", tr.lit("Create master")),
                KeyHint::new("Ctrl+H", tr.lit("Change mode")),
            ]
            .into_iter()
            .chain(
                self.tax_card
                    .enabled()
                    .then(|| KeyHint::new("Alt+T", self.tax_card.key_label(tr))),
            )
            .chain(self.mark_hints(tr))
            .chain([
                KeyHint::new("Ctrl+A", tr.lit("Save")),
                KeyHint::new("Esc", tr.lit("Back")),
            ])
            .collect(),
            InvoiceKind::Purchase => self.purchase_keys(tr),
            InvoiceKind::CreditNote | InvoiceKind::DebitNote => self.note_keys(tr),
        }
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        crate::keymap::follow_company(&mut self.keymap, ctx.books.as_ref());
        // An alteration the engine took closes the screen: back to where it was opened from.
        if self.alteration.as_ref().is_some_and(|a| a.saved) {
            return ScreenAction::Pop;
        }
        // A question or a panel on top of the sheet takes the keys itself: nothing to wait for.
        let on_top = self.confirm_discard
            || self.confirming_save
            || self.mode_list.is_some()
            || self.create.is_some()
            || self.alloc.is_some()
            || self.cost.is_some()
            || self.missing_tax.asking()
            || self.entry_print.preview().is_some();
        if self.type_ahead.lost_keyboard(ui.ctx(), on_top) {
            self.focus_pending = true;
        }
        let settled = on_top || (!self.focus_pending && self.keyboard_on == Some(self.focus));
        self.type_ahead.begin(ui.ctx(), settled);
        if self.create_ui(ui, ctx) {
            return ScreenAction::Stay;
        }
        // A save that is out is polled first; the form is drawn either way, taking no input while
        // it waits.
        self.wait_for_post(ui);
        if self.draw_print(ui, ctx) {
            return ScreenAction::Stay;
        }
        self.lock_date = ctx.lock_date;
        self.drive_compute(ui, ctx);
        self.drive_faithful(ui, ctx);
        self.drive_extras(ui, ctx);
        self.drive_tracking(ui, ctx);
        self.drive_order(ui, ctx);
        self.drive_prices(ui, ctx);
        let action = if let Some(books) = ctx.books.as_ref() {
            self.draw(ui, &books.masters)
        } else {
            crate::ui::skeleton::waiting_for_books(
                ui,
                ctx.api.is_some(),
                &self.title(&ctx.tr),
                &no_books_text(ctx, &ctx.tr),
            );
            ScreenAction::Stay
        };
        if ctx.api.is_some() {
            self.send_saves(ctx);
            self.poll_ledger_create(ui);
            self.send_ledger_creates(ctx);
            self.drive_missing_tax(ui, ctx);
        }
        action
    }
}

/// What the screen says when it has no books to draw from.
fn no_books_text(ctx: &AppCtx, tr: &Tr) -> String {
    if ctx.api.is_some() {
        tr.t("invoice.no_masters")
    } else {
        tr.t("invoice.no_company")
    }
}

impl ItemInvoiceScreen {
    /// Ctrl+P and the print preview. `true` while the preview (or its busy note) takes the
    /// screen, so the sheet is not drawn and takes no key.
    fn draw_print(&mut self, ui: &mut Ui, ctx: &AppCtx) -> bool {
        if let Some(note) = self.entry_print.tick(ctx) {
            self.notice = Some(match note {
                crate::screens::report_view::Notice::Info(s) => Notice::Info(s),
                crate::screens::report_view::Notice::Error(s) => Notice::Error(s),
            });
        }
        let busy = self.posting.is_some()
            || self.creating.is_some()
            || self.create.is_some()
            || self.confirming_save
            || self.missing_tax.asking()
            || self.confirm_discard;
        if !busy {
            let title = self.title(&ctx.tr);
            self.entry_print.print_if_due(ctx, &title);
            match self
                .entry_print
                .on_ctrl_p(ui, ctx, &title, self.has_unsaved_lines())
            {
                PrintKey::None | PrintKey::Started => {}
                PrintKey::Said(text) => self.notice = Some(Notice::Info(text)),
            }
        }
        self.entry_print.show(ui)
    }

    /// Hands in the tax answer when the worker has it, and asks for the tax of the invoice as it
    /// now stands when it is complete and no answer or request exists for it (card C2). Without a
    /// worker nothing is asked, and the screen keeps saying tax is not computed.
    fn drive_compute(&mut self, ui: &Ui, ctx: &AppCtx) {
        let (Some(worker), Some(books)) = (ctx.api.as_ref(), ctx.books.as_ref()) else {
            return;
        };
        if self.extras.follow_books(ctx) {
            // The tax was worked out on the books as they were.
            self.forget_answers();
        }
        if let Some((voucher, mut ticket)) = self.computing.take() {
            match compute::settle(&mut ticket) {
                Some(reply) => {
                    let computed = matches!(reply.gst, Ok(Outcome::Value(_)));
                    // A company without GST has no e-invoice to check (round s27).
                    if computed && self.draft.gst_enabled && self.draft.kind == InvoiceKind::Sales {
                        let draft = voucher.clone();
                        self.einvoice =
                            EInvoiceState::Checking(worker.run(move |api| {
                                api.einvoice_check(&draft).map_err(|e| e.to_string())
                            }));
                    }
                    self.set_gst(voucher, compute::to_result(reply.gst));
                    self.set_tax_questions(reply.questions);
                    self.missing_tax.set(reply.missing);
                }
                None => self.computing = Some((voucher, ticket)),
            }
        }
        self.poll_einvoice();
        if self.computing.is_none()
            && let Some(voucher) = self.take_compute_request(&books.masters)
        {
            self.einvoice = EInvoiceState::Unknown;
            let ticket = compute::send(
                worker,
                voucher.clone(),
                self.requested_bills().to_vec(),
                (self.draft.gst_enabled, self.draft.received_in),
                self.tax_picks().clone(),
            );
            self.computing = Some((voucher, ticket));
        }
        if self.computing.is_some() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        // Alt+T asks about the voucher the engine's tax made, which carries the party line.
        if self
            .tax_card
            .drive(worker, self.computed_voucher(&books.masters))
        {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
    }

    /// The books changed: the tax is asked for again, and an alteration is checked again to give
    /// the stored invoice back. What was typed stays.
    fn forget_answers(&mut self) {
        self.computing = None;
        self.requested = None;
        self.answer = None;
        self.tax_questions.clear();
        if let Some(a) = self.alteration.as_mut() {
            a.checking = None;
            a.faithful = None;
        }
    }

    /// For an alteration, asks the engine once about the invoice exactly as it opened and keeps
    /// whether its lines and tax are the stored ones (the `alter` module). Until it answers, Save
    /// says the invoice is being checked.
    fn drive_faithful(&mut self, ui: &Ui, ctx: &AppCtx) {
        let (Some(worker), Some(books)) = (ctx.api.as_ref(), ctx.books.as_ref()) else {
            return;
        };
        let Some(a) = self.alteration.as_mut() else {
            return;
        };
        if a.faithful.is_some() {
            return;
        }
        let masters = &books.masters;
        let mut draft = a.opened.clone();
        let mut base = a.typed.as_ref().unwrap_or(&a.stored).clone();
        // An invoice saved with no GSTIN recorded is checked as one of the GSTIN chosen now, once
        // there is one (round s110): without it no tax can be worked out to compare.
        if draft.registration.is_missing() {
            let Some(gstin) = self.draft.registration.chosen() else {
                return;
            };
            draft.registration.choose(gstin);
            base.rare.gst_registration = Some(gstin.clone());
        }
        let opened = match draft.build_voucher(masters, self.fy) {
            Ok(v) => v,
            Err(e) => {
                a.faithful = Some(Err(e.to_string()));
                return;
            }
        };
        match a.checking.as_mut() {
            None => {
                let bills = match draft.party_bills(masters) {
                    Ok(b) => b,
                    Err(e) => {
                        a.faithful = Some(Err(e.to_string()));
                        return;
                    }
                };
                a.checking = Some(compute::send(
                    worker,
                    opened,
                    bills,
                    (draft.gst_enabled, draft.received_in),
                    ledgerly_api::saved_tax_picks(masters, &a.stored),
                ));
                crate::ui::skeleton::poll_repaint(ui.ctx());
            }
            Some(ticket) => match compute::settle(ticket) {
                None => crate::ui::skeleton::poll_repaint(ui.ctx()),
                Some(reply) => {
                    a.checking = None;
                    a.faithful = Some(match compute::to_result(reply.gst) {
                        GstResult::Computed(block) => {
                            let untouched =
                                super::alter::merged(&base, with_engine_lines(opened, &block));
                            super::alter::faithful(&base, &untouched)
                        }
                        GstResult::Unsupported(u) => Err(u.reason),
                        GstResult::Failed(m) => Err(m),
                    });
                    ui.ctx().request_repaint();
                }
            },
        }
    }

    /// Takes the e-invoice check's answer when the worker has it.
    fn poll_einvoice(&mut self) {
        let EInvoiceState::Checking(ticket) = &mut self.einvoice else {
            return;
        };
        let answer = match ticket.poll() {
            Poll::Pending | Poll::Taken => return,
            Poll::Ready(reply) => reply,
            Poll::Lost => Err("the engine stopped before it answered".to_owned()),
        };
        self.einvoice = match answer {
            Ok(Outcome::Value(())) => EInvoiceState::Ready,
            Ok(Outcome::Unsupported(u)) => EInvoiceState::NotReady(u.reason),
            Err(message) => EInvoiceState::NotReady(message),
        };
    }

    /// Asks the engine for the number the voucher will get and the party's balance after it, and
    /// finds the party's last narration for Alt+R. All three are the engine's or the books' own
    /// words; the screen adds nothing to them.
    fn drive_extras(&mut self, ui: &Ui, ctx: &AppCtx) {
        if let Some(books) = ctx.books.as_ref() {
            self.find_last_narration(books);
        }
        if let Some(books) = ctx.books.as_ref() {
            // The engine cannot know a batch this invoice is about to create.
            let new_batches = self
                .draft
                .planned_batches(&books.masters)
                .is_ok_and(|batches| !batches.is_empty());
            let worker = ctx.api.as_ref().filter(|_| !new_batches);
            let draft = self.saveable(&books.masters);
            if self.extras.gate.drive(worker, draft) {
                crate::ui::skeleton::poll_repaint(ui.ctx());
            }
        }
        let (Some(worker), Some(books)) = (ctx.api.as_ref(), ctx.books.as_ref()) else {
            return;
        };
        // An alteration keeps its number, so none is asked (round s33). Its party balance is asked
        // with the stored invoice replaced (`extras.altering`, round s54), not counted twice.
        let altering = self.alteration.is_some();
        let date = parse_entry_date(&self.draft.date_text, self.fy).ok();
        // With several GSTINs each has its own numbers, so none is shown before one is chosen.
        let unknown = self.draft.registration.is_missing();
        if unknown {
            self.extras.forget_number();
        }
        let want = date.filter(|_| !altering && !unknown).map(|d| {
            (
                self.draft.type_id,
                d,
                self.draft.registration.chosen().cloned(),
            )
        });
        let number_busy = self.extras.drive_number(worker, want);
        self.prefill_number();
        let balance_want = self
            .balance_ledger()
            .zip(self.computed_voucher(&books.masters))
            .filter(|_| self.balance_checked());
        let balance_busy = self.extras.drive_balance(worker, balance_want);
        let invoiced_busy = self.extras.drive_invoiced(worker, self.invoiced_key());
        if number_busy || balance_busy || invoiced_busy {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
    }

    /// The note above the sheet of a form filled from a supplier's bill (round s112).
    fn draw_bill_lines(&self, ui: &mut Ui) {
        let lines = self.bill_lines();
        if lines.is_empty() {
            return;
        }
        // Something read and not confirmed, or left over, is the person's to look at.
        let kind = if self.bill_has_notes() {
            crate::ui::note::NoteKind::Warn
        } else {
            crate::ui::note::NoteKind::Info
        };
        crate::ui::note::note(ui, kind, &lines.join("\n"));
        ui.add_space(8.0);
    }

    /// Finds the narration of the party's latest voucher of this type, for Alt+R.
    fn find_last_narration(&mut self, books: &ledgerly_model::Books) {
        let party = self.draft.party;
        if self
            .last_narration
            .as_ref()
            .is_some_and(|(p, _)| *p == party)
        {
            return;
        }
        let text = party.and_then(|p| {
            books
                .vouchers
                .values()
                .filter(|v| {
                    v.type_id == self.draft.type_id
                        && v.party == Some(p)
                        && !v.narration.trim().is_empty()
                })
                .max_by_key(|v| (v.date, v.id))
                .map(|v| v.narration.to_string())
        });
        self.last_narration = Some((party, text));
    }

    /// Sends the voucher the user asked to save to the worker. Without a worker nothing can be
    /// posted, and the screen says so.
    fn send_saves(&mut self, ctx: &AppCtx) {
        // Without a worker the host takes the request itself, so it stays in the outbox.
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        if let Some(voucher) = self.take_save_request() {
            // The tax is worked out first, then the new batch numbers the lines name are created,
            // then the voucher is posted.
            let batches: Vec<Command> = self
                .take_new_batches()
                .into_iter()
                .map(Command::CreateBatch)
                .collect();
            if self.alteration.is_some() {
                self.posting = Some(submit::send_alteration_from(
                    worker,
                    batches,
                    voucher,
                    self.extras.gate.stand(),
                ));
                self.notice = Some(Notice::Info(ctx.tr.t("invoice.saving")));
                return;
            }
            let shown = self.extras.number_shown(&voucher);
            let stand = self.extras.gate.stand();
            self.posting = Some(match &self.from_bill {
                Some(bill) => submit::send_bill_voucher(
                    worker,
                    batches,
                    voucher,
                    shown,
                    (stand, bill.draft, bill.told_of_same),
                ),
                None => submit::send_voucher_from(worker, batches, voucher, shown, stand),
            });
            self.notice = Some(Notice::Info(ctx.tr.t("invoice.saving")));
        }
    }

    /// Polls the post in progress; the notice "Saving..." stays up until the worker answers.
    fn wait_for_post(&mut self, ui: &Ui) {
        let Some(ticket) = self.posting.as_mut() else {
            return;
        };
        if let Some(reply) = submit::settle(ticket) {
            self.posting = None;
            self.finish_post(reply);
        } else {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
    }

    /// Shows the engine's answer. A booked invoice starts a fresh one; anything else keeps the
    /// draft and says why nothing was saved.
    fn finish_post(&mut self, reply: CommandReply) {
        match reply {
            CommandReply::Booked(_) if self.alteration.is_some() => {
                if let Some(a) = self.alteration.as_mut() {
                    a.saved = true;
                }
            }
            CommandReply::Booked(result) => {
                self.entry_print.remember(result.posted);
                self.confirm_saved();
            }
            CommandReply::Unsupported(u) if u.what == ledgerly_api::SAME_BILL => {
                if let Some(bill) = self.from_bill.as_mut() {
                    bill.told_of_same = true;
                }
                self.save_failed(&crate::i18n::tf(
                    "s112.form.same_bill",
                    &[("reason", &u.reason)],
                ));
            }
            CommandReply::Unsupported(u) => {
                self.save_failed(&format!("not supported yet: {} ({})", u.what, u.reason));
            }
            CommandReply::Failed(reason) => {
                // The number may be taken: the screen asks for the next one again.
                self.extras.forget_number();
                self.save_failed(&reason);
            }
        }
    }
}

/// The three parts of the note under the narration (lead, bold sentence, the rest): which tax
/// applies, from the engine's own `heads`, and the states that decide it.
///
/// A sale (and a credit note) is supplied by the company, so the company's own state is the
/// supplier's. A purchase (and a debit note) is supplied by the party, whose state is
/// `supplier`; without it there is nothing honest to say, so no note is made.
#[must_use]
pub fn place_note_parts(
    kind: InvoiceKind,
    heads: &[&str],
    place: StateCode,
    home: StateCode,
    supplier: Option<StateCode>,
    pack_version: &str,
) -> Option<(String, &'static str, String)> {
    let rates = crate::i18n::tf("s110.place.rates", &[("pack", pack_version)]);
    let say = |key: &str, other: StateCode| {
        crate::i18n::tf(
            key,
            &[
                ("place", place.name()),
                ("place_code", &place.get().to_string()),
                ("state", other.name()),
                ("state_code", &other.get().to_string()),
            ],
        )
    };
    let (inter, intra) = match kind {
        InvoiceKind::Sales | InvoiceKind::CreditNote => (
            say("s110.place.sale_inter", home),
            say("s110.place.sale_intra", home),
        ),
        InvoiceKind::Purchase | InvoiceKind::DebitNote => {
            let supplier = supplier?;
            (
                say("s110.place.purchase_inter", supplier),
                say("s110.place.purchase_intra", supplier),
            )
        }
    };
    if heads.contains(&"IGST") {
        Some((inter, "IGST applies.", rates))
    } else if heads.contains(&"CGST") && (heads.contains(&"SGST") || heads.contains(&"UTGST")) {
        let bold: &'static str = if heads.contains(&"SGST") {
            "Tax splits into CGST and SGST."
        } else {
            "Tax splits into CGST and UTGST."
        };
        Some((intra, bold, rates))
    } else {
        None
    }
}

/// A mode as the mode list names it.
fn mode_name(mode: InvoiceMode) -> String {
    crate::i18n::lit(match mode {
        InvoiceMode::Item => "Item invoice",
        InvoiceMode::Accounting => "Accounting invoice",
        InvoiceMode::AsVoucher => "As voucher",
    })
}

/// The few words under a mode's name in the mode list.
fn mode_blurb(mode: InvoiceMode) -> String {
    crate::i18n::lit(match mode {
        InvoiceMode::Item => "Stock items, quantity and rate",
        InvoiceMode::Accounting => "Ledgers and amounts",
        InvoiceMode::AsVoucher => "Dr and Cr ledger lines",
    })
}

/// The caption of the party box: "Buyer" when the value was received in cash or a bank (the
/// product's Party Details, mock `sales-invoice.alter-cash`), the kind's own caption otherwise.
fn party_caption(kind: InvoiceKind, received: bool) -> &'static str {
    match (kind, received) {
        (InvoiceKind::Sales | InvoiceKind::DebitNote, true) => "Buyer",
        (InvoiceKind::Purchase | InvoiceKind::CreditNote, true) | (_, false) => kind.party_label(),
    }
}

/// The read-only "Received in" box of an invoice whose value was received in cash or a bank:
/// the ledger, kept as saved. Nothing when `received` is `None`.
fn received_in_field(ui: &mut Ui, total: f32, received: Option<&str>) {
    let Some(name) = received else {
        return;
    };
    sheet::fld(
        ui,
        total,
        1,
        |ui| sheet::caption(ui, &crate::i18n::lit("Received in"), None),
        |ui| {
            sheet::read_only(ui, |ui| {
                ui.label(
                    RichText::new(format!("{name} \u{b7} {}", crate::i18n::lit("as saved")))
                        .size(TEXT_BODY)
                        .color(tokens(ui).text),
                );
            });
        },
    );
}

#[cfg(test)]
mod tax_note_tests {
    use super::{balance_text, tax_after_complete};
    use crate::i18n::Tr;
    use ledgerly_api::LedgerClosing;
    use ledgerly_core::{Paise, SignedAmount};

    #[test]
    fn a_nil_balance_reads_nil_and_names_no_ledger_number() {
        // Seen in the s31 release walk: a party with no balance yet read "balance not shown (the
        // trial balance has no row for ledger 21...)". The engine now says Nil; TallyPrime's word
        // for a zero balance is "Nil" (help.tallysolutions.com/docs/te9rel66/Reports/
        // Display_Registers_Ledgers/Set_Opbalances_to_Zero.htm, read 2026-12-05).
        assert_eq!(balance_text(LedgerClosing::Nil), "nil");
        assert_eq!(
            balance_text(LedgerClosing::Balance(SignedAmount::dr(Paise::new(
                908_600
            )))),
            "\u{20b9}9,086.00 Dr"
        );
    }

    #[test]
    fn a_reason_that_ends_its_own_sentence_is_not_given_a_second_full_stop() {
        // Seen in the s31 release walk: "...create it in Masters.." under an unknown item.
        let tr = Tr::default();
        let why = "line 1: no item named \"Drip\". Pick one from the list or create it in Masters.";
        assert_eq!(
            tax_after_complete(&tr, why),
            "Tax appears once the invoice is complete: line 1: no item named \"Drip\". Pick one \
             from the list or create it in Masters."
        );
        assert_eq!(
            tax_after_complete(&tr, "Sales ledger is required"),
            "Tax appears once the invoice is complete: Sales ledger is required."
        );
    }
}
