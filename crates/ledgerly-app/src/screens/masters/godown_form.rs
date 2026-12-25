//! The godown form: its name, the godown it is under, and which GSTIN of the company its stock is
//! under (round s111; [`GodownPlace`]).
//!
//! The company's registrations are not in the masters the form is drawn from, so the screen gives
//! them through [`set_own_gstins`] before it draws. A company with none is not asked.

use egui::{Id, Ui};
use ledgerly_core::StateCode;
use ledgerly_model::{GodownPlace, GstRegistration, Masters};

use super::draft::GodownDraft;
use super::form_ui::{choose_opt, sorted_options, text_row};
use crate::i18n::t;

fn gstins_key() -> Id {
    Id::unique("masters-godown-own-gstins")
}

/// Tells the godown form the company's GST registrations.
pub(super) fn set_own_gstins(ctx: &egui::Context, held: &[GstRegistration]) {
    let held = held.to_vec();
    ctx.data_mut(|d| d.insert_temp(gstins_key(), held));
}

/// Draws the godown form. `editing` is the godown altered, which cannot be under itself.
pub(super) fn draw(ui: &mut Ui, masters: &Masters, d: &mut GodownDraft, editing: Option<u64>) {
    text_row(ui, 2, &t("voucher.create_form.name"), &mut d.name);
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
        &t("masters.field.under"),
        &mut d.parent,
        &t("masters.field.primary"),
        &options,
    );
    let held: Vec<GstRegistration> = ui
        .ctx()
        .data(|x| x.get_temp(gstins_key()))
        .unwrap_or_default();
    // An answer already given stays in view when the company has no GSTIN any more.
    if held.is_empty() && d.gst_place.is_none() {
        return;
    }
    place_row(ui, &held, &mut d.gst_place);
}

fn place_row(ui: &mut Ui, held: &[GstRegistration], place: &mut Option<GodownPlace>) {
    let places = places(held, place.as_ref());
    let options: Vec<(usize, String)> = places
        .iter()
        .enumerate()
        .map(|(i, p)| (i, place_text(p)))
        .collect();
    let mut at = place
        .as_ref()
        .and_then(|p| places.iter().position(|q| q == p));
    choose_opt(
        ui,
        2,
        "gd-gstin",
        &t("masters.godown.gstin"),
        &mut at,
        &t("masters.godown.gstin_not_said"),
        &options,
    );
    *place = at.and_then(|i| places.get(i).cloned());
}

/// The answers to choose from: each GSTIN of the company, a third party's place, and each State
/// where the company has no GSTIN. `now` is added when it is none of them any more.
fn places(held: &[GstRegistration], now: Option<&GodownPlace>) -> Vec<GodownPlace> {
    let mut out: Vec<GodownPlace> = held
        .iter()
        .map(|r| GodownPlace::Registration(r.gstin.clone()))
        .collect();
    out.push(GodownPlace::ThirdParty);
    out.extend(
        StateCode::all()
            // Two codes from before a merger or reorganisation, and one that is no place.
            .filter(|s| ![25, 28, 99].contains(&s.get()))
            .filter(|s| held.iter().all(|r| r.state != *s))
            .map(GodownPlace::Unregistered),
    );
    if let Some(now) = now
        && !out.contains(now)
    {
        out.push(now.clone());
    }
    out
}

fn place_text(place: &GodownPlace) -> String {
    match place {
        GodownPlace::Registration(gstin) => match gstin.state() {
            Some(state) => format!("{gstin} {}", state.name()),
            None => gstin.to_string(),
        },
        GodownPlace::Unregistered(state) => {
            t("masters.godown.state_without_gstin").replace("{state}", state.name())
        }
        GodownPlace::ThirdParty => t("masters.godown.third_party"),
    }
}
