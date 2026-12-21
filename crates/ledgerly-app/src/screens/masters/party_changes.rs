//! The dated changes of a party's GST registration: the rows of the ledger form, the check that
//! turns them into the party's [`PartyRegistration`] entries, and their drawing (round s110).
//!
//! A customer who registers, cancels or takes another GSTIN gets a new row from that day, never a
//! new figure over the old one, so the returns of the earlier months stay as they were
//! (`ledgerly_model::party_registration` gives the source). The registration above the rows is the
//! one before the first of them.

use egui::{FontId, RichText, Ui, vec2};
use ledgerly_core::{FinancialYear, Gstin, StateCode, Uin};
use ledgerly_model::party_registration::PartyRegistration;
use ledgerly_model::{Address, Books, PartyDetails, RegistrationType};

use super::MasterError;
use super::check::invalid;
use super::draft::PartyDraft;
use super::form_ui::{
    COLUMNS, FIELD_HEIGHT, GAP_X, REGISTRATIONS, choose_one_bare, fld, named, one_line,
    registration_label, span_width,
};
use crate::theme::{TEXT_INPUT, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::tokens;

/// The name of the rows in a refusal.
const FIELD: &str = "Registration changes";

/// One change as typed. A row nothing was typed or chosen in is left out when saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyChangeRow {
    /// Applicable From, as typed, with its year (day-month-year).
    pub from: String,
    /// Registration type.
    pub registration: RegistrationType,
    /// The GSTIN, or a UIN holder's UIN; empty for a party with neither.
    pub number: String,
    /// The State; `None` takes the number's, or leaves it as before when there is no number.
    pub state: Option<StateCode>,
    /// The address from that day, its lines separated by commas; empty leaves it as before.
    pub address: String,
    /// The PIN code of that address.
    pub pincode: String,
    /// The address as stored, kept line for line while its text is not changed.
    pub stored_address: Option<Address>,
}

impl Default for PartyChangeRow {
    fn default() -> Self {
        PartyChangeRow {
            from: String::new(),
            registration: RegistrationType::Regular,
            number: String::new(),
            state: None,
            address: String::new(),
            pincode: String::new(),
            stored_address: None,
        }
    }
}

/// The changes of `party` as the form shows them.
pub(super) fn rows_of(party: &PartyDetails) -> Vec<PartyChangeRow> {
    party
        .registration_changes
        .iter()
        .map(|c| PartyChangeRow {
            from: crate::screens::voucher_entry::format_entry_date(c.from),
            registration: c.registration,
            number: c
                .gstin
                .as_ref()
                .map(|g| g.as_str().to_owned())
                .or_else(|| c.uin.as_ref().map(|u| u.as_str().to_owned()))
                .unwrap_or_default(),
            state: c.state,
            address: c.address.as_ref().map_or_default(address_text),
            pincode: c
                .address
                .as_ref()
                .and_then(|a| a.pincode.clone())
                .unwrap_or_default(),
            stored_address: c.address.clone(),
        })
        .collect()
}

fn address_text(a: &Address) -> String {
    a.lines.join(", ")
}

/// The rows as the party holds them, in date order, after `party`, the registration they start
/// from. Refused with the reason when a row is not complete or the changes cannot be kept.
pub(super) fn build(
    rows: &[PartyChangeRow],
    mut party: PartyDetails,
    books: &Books,
) -> Result<PartyDetails, MasterError> {
    let fy = FinancialYear::containing(books.company.books_begin)
        .map_err(|e| invalid(FIELD, e.to_string()))?;
    let mut dated = Vec::new();
    for row in rows.iter().filter(|r| **r != PartyChangeRow::default()) {
        let typed = row.from.trim();
        // The rows run over many years, so a day and month alone would be put in the first one.
        if typed.split(['-', '/']).count() != 3 {
            return Err(invalid(
                FIELD,
                "each change needs the day it applies from, with its year",
            ));
        }
        let from = crate::screens::voucher_entry::parse_entry_date(typed, fy)
            .map_err(|e| invalid(FIELD, e.to_string()))?;
        dated.push((from, row));
    }
    dated.sort_by_key(|(from, _)| *from);
    let mut state = party.state;
    for (from, row) in dated {
        let change = change_of(row, from, state, &party.address.country)?;
        state = change.state;
        party.registration_changes.push(change);
    }
    match party.changes_problem() {
        Some(why) => Err(invalid(FIELD, why)),
        None => Ok(party),
    }
}

/// One row as an entry from `from`, on a party that was in `before` until then.
fn change_of(
    row: &PartyChangeRow,
    from: ledgerly_core::Date,
    before: Option<StateCode>,
    country: &str,
) -> Result<PartyRegistration, MasterError> {
    let number = row.number.trim();
    let (gstin, uin) = if number.is_empty() {
        (None, None)
    } else if row.registration == RegistrationType::Uin {
        let uin = Uin::parse(number).map_err(|e| invalid("UIN", e.to_string()))?;
        (None, Some(uin))
    } else {
        let gstin =
            Gstin::parse(number).map_err(|e| invalid("GSTIN", super::view::gstin_message(&e)))?;
        (Some(gstin), None)
    };
    let of_number = gstin
        .as_ref()
        .and_then(Gstin::state)
        .or_else(|| uin.as_ref().and_then(Uin::state));
    let state = row.state.or(of_number).or(before);
    Ok(PartyRegistration {
        from,
        registration: row.registration,
        gstin,
        uin,
        state,
        address: address_of(row, state, country)?,
    })
}

/// The address of a row in `state`; `None` when the row gives none.
fn address_of(
    row: &PartyChangeRow,
    state: Option<StateCode>,
    country: &str,
) -> Result<Option<Address>, MasterError> {
    let (text, pincode) = (row.address.trim(), row.pincode.trim());
    if text.is_empty() && pincode.is_empty() {
        return Ok(None);
    }
    if !pincode.is_empty() && (pincode.len() != 6 || !pincode.bytes().all(|b| b.is_ascii_digit())) {
        return Err(invalid("PIN code", "an Indian PIN code has six digits"));
    }
    let lines = match &row.stored_address {
        Some(a) if address_text(a) == row.address => a.lines.clone(),
        Some(_) | None => text
            .split(',')
            .map(|l| l.trim().to_owned())
            .filter(|l| !l.is_empty())
            .collect(),
    };
    Ok(Some(Address {
        lines,
        pincode: (!pincode.is_empty()).then(|| pincode.to_owned()),
        state,
        country: country.to_owned(),
    }))
}

/// The dated changes, then one blank row; typing in the blank row adds it to the draft.
pub(super) fn draw(ui: &mut Ui, p: &mut PartyDraft) {
    let title = crate::i18n::t("masters.field.registration_changes");
    let captions = [
        crate::i18n::t("masters.field.applicable_from"),
        crate::i18n::t("masters.field.registration"),
        crate::i18n::t("masters.field.gstin_or_uin"),
        crate::i18n::t("masters.field.state"),
    ];
    let mut states: Vec<(Option<StateCode>, String)> =
        vec![(None, crate::i18n::t("masters.field.state_as_number"))];
    states.extend(StateCode::all().map(|s| (Some(s), format!("{:02} {}", s.get(), s.name()))));
    fld(ui, COLUMNS, "", |ui| {
        let t = tokens(ui);
        ui.label(
            RichText::new(&title)
                .size(TEXT_INPUT)
                .strong()
                .color(t.text),
        );
        ui.label(
            RichText::new(crate::i18n::t("masters.note.registration_changes"))
                .size(TEXT_META)
                .color(t.text_3),
        );
        let width = span_width(ui, 1);
        let mut spare = PartyChangeRow::default();
        let mut remove = None;
        egui::Grid::new("p-change-rows")
            .num_columns(4)
            .min_col_width(width)
            .spacing(vec2(GAP_X, 6.0))
            .show(ui, |ui| {
                for caption in &captions {
                    ui.label(RichText::new(caption).size(TEXT_META).color(t.text_2));
                }
                ui.end_row();
                let kept = p.changes.len();
                let rows = p.changes.iter_mut().chain(std::iter::once(&mut spare));
                for (i, row) in rows.enumerate() {
                    draw_row(ui, i, row, width, &captions, &states);
                    ui.end_row();
                    if i < kept && draw_address(ui, row, width) {
                        remove = Some(i);
                    }
                    if i < kept {
                        ui.end_row();
                    }
                }
            });
        if spare != PartyChangeRow::default() {
            p.changes.push(spare);
        }
        if let Some(i) = remove {
            p.changes.remove(i);
        }
    });
    ui.end_row();
}

fn cell(ui: &mut Ui, label: &str, text: &mut String, width: f32) {
    one_line(
        ui,
        label,
        egui::TextEdit::singleline(text)
            .font(FontId::proportional(TEXT_INPUT))
            .min_size(vec2(0.0, FIELD_HEIGHT))
            .desired_width(width),
    );
}

/// The four cells of row `i`.
fn draw_row(
    ui: &mut Ui,
    i: usize,
    row: &mut PartyChangeRow,
    width: f32,
    captions: &[String; 4],
    states: &[(Option<StateCode>, String)],
) {
    let [from, registration, number, state] = captions;
    cell(ui, from, &mut row.from, width);
    choose_one_bare(
        ui,
        &format!("p-change-reg-{i}"),
        registration,
        width,
        &mut row.registration,
        &named(&REGISTRATIONS, registration_label),
    );
    cell(ui, number, &mut row.number, width);
    choose_one_bare(
        ui,
        &format!("p-change-state-{i}"),
        state,
        width,
        &mut row.state,
        states,
    );
}

/// The address of a change and its PIN code, under the row; `true` when the change is to go.
fn draw_address(ui: &mut Ui, row: &mut PartyChangeRow, width: f32) -> bool {
    let t = tokens(ui);
    let note = crate::i18n::t("masters.field.address_from_then");
    ui.label(RichText::new(&note).size(TEXT_META).color(t.text_2));
    cell(ui, &note, &mut row.address, width);
    cell(
        ui,
        &crate::i18n::t("masters.field.pin_code"),
        &mut row.pincode,
        width,
    );
    button(
        ui,
        &crate::i18n::t("masters.action.remove_change"),
        None,
        ButtonKind::Secondary,
    )
    .clicked()
}
