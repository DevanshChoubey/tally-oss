//! Alt+J on a Payment: what the engine needs to deduct tax on an advance (round s98; mock
//! `payment.advance-tds`, `payment.advance-tds-below` and `payment.advance-tds-gst`).
//!
//! A payment with an Advance reference on a deductee's line is a sum paid before the bill. The
//! card asks the nature of payment, whether the amount has GST in it and, when it has, the GST the
//! agreement shows separately (round s111; tax is worked without that GST), and the payment keeps
//! the answers (`ledgerly_api::tds::voucher::ADVANCE_TDS_KEY`). Nothing is worked out here: the
//! engine deducts the tax when the payment is saved, and Alt+T shows its working.

use std::collections::BTreeSet;

use egui::Ui;
use ledgerly_api::tds::masters::TdsLedgerRole;
use ledgerly_api::tds::rules::TdsNature;
use ledgerly_api::tds::voucher::{AdvanceTds, stored_advance_gst, stored_advance_tds};
use ledgerly_core::{LedgerId, Paise};
use ledgerly_model::Voucher;

use super::state::VoucherEntryScreen;
use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest};
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::{bold_font, para, para_text, tokens};
use crate::worker::ApiWorker;

/// The natures an advance is worked for.
pub(crate) const NATURES: [TdsNature; 6] = [
    TdsNature::Contractor,
    TdsNature::Commission,
    TdsNature::ProfessionalFees,
    TdsNature::TechnicalFees,
    TdsNature::DirectorRemuneration,
    TdsNature::PurchaseOfGoods,
];

/// The card's state: whether Alt+J opened it and what was chosen.
#[derive(Debug, Default)]
pub(crate) struct AdvanceTdsCard {
    open: bool,
    nature: Option<TdsNature>,
    includes_gst: Option<bool>,
    /// The GST in the advance, as typed.
    gst_text: String,
    /// The ledgers TDS is deducted from, once the engine has said.
    deductees: Option<BTreeSet<LedgerId>>,
    deductees_call: Latest<BTreeSet<LedgerId>>,
}

impl AdvanceTdsCard {
    /// Whether the card is on screen.
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Alt+J: opens the card, or closes it.
    pub(crate) fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// Asks the engine (once, and again when the books changed; only when the company has TDS) which ledgers are deductees.
    /// `true` while a call is out.
    pub(crate) fn drive(&mut self, worker: &ApiWorker, tds_on: bool) -> bool {
        if tds_on
            && (self.deductees.is_none() || self.deductees_call.is_stale())
            && !self.deductees_call.is_pending()
        {
            self.deductees_call.start(worker, |api| {
                api.tds_ledger_roles().map_or_default(|roles| {
                    roles
                        .into_iter()
                        .filter(|(_, role)| matches!(role, TdsLedgerRole::Deductee { .. }))
                        .map(|(id, _)| id)
                        .collect()
                })
            });
        }
        match self.deductees_call.poll() {
            Some(Done::Ready(set)) => self.deductees = Some(set),
            Some(Done::Lost) => self.deductees = Some(BTreeSet::new()),
            None => {}
        }
        self.deductees_call.is_pending()
    }

    /// Whether the advance is to a deductee of a company with TDS: only then does the card and
    /// its note appear.
    pub(crate) fn applies(&self, tds_on: bool, party: Option<LedgerId>) -> bool {
        tds_on
            && party
                .zip(self.deductees.as_ref())
                .is_some_and(|(id, set)| set.contains(&id))
    }

    /// What the card holds as answers, when both are given.
    pub(crate) fn details(&self) -> Option<AdvanceTds> {
        Some(AdvanceTds {
            nature: self.nature?,
            includes_gst: self.includes_gst?,
        })
    }

    /// The GST typed, when the amount has GST in it and the figure can be read as one above nil.
    fn gst(&self) -> Option<Paise> {
        if self.includes_gst != Some(true) {
            return None;
        }
        crate::screens::masters::parse_rupees("GST", &self.gst_text)
            .ok()
            .filter(|p| !p.is_zero())
    }

    /// Takes the answers a saved payment keeps, so an alteration shows them.
    pub(crate) fn load(&mut self, stored: &Voucher) {
        if let Some(Ok(details)) = stored_advance_tds(stored) {
            self.nature = Some(details.nature);
            self.includes_gst = Some(details.includes_gst);
            self.gst_text =
                stored_advance_gst(stored).map_or_default(|p| p.to_rupees().to_string());
        }
    }

    /// The rows of the card: the nature, then whether the amount has GST in it.
    fn draw_fields(&mut self, ui: &mut Ui, tr: &Tr) {
        let t = tokens(ui);
        ui.label(para_text(
            &tr.t("voucher.advtds.nature"),
            TEXT_BODY,
            t.text_2,
        ));
        ui.horizontal_wrapped(|ui| {
            for nature in NATURES {
                let _pick = ui.radio_value(&mut self.nature, Some(nature), tr.lit(nature.label()));
            }
        });
        ui.horizontal(|ui| {
            ui.label(para_text(&tr.t("voucher.advtds.gst"), TEXT_BODY, t.text_2));
            let _without = ui.radio_value(
                &mut self.includes_gst,
                Some(false),
                tr.t("voucher.advtds.without_gst"),
            );
            let _with = ui.radio_value(
                &mut self.includes_gst,
                Some(true),
                tr.t("voucher.advtds.with_gst"),
            );
        });
        if self.includes_gst == Some(true) {
            ui.horizontal(|ui| {
                let label = ui.label(para_text(
                    &tr.t("voucher.advtds.gst_shown"),
                    TEXT_BODY,
                    t.text_2,
                ));
                ui.add(
                    egui::TextEdit::singleline(&mut self.gst_text)
                        .id_salt("voucher-advtds-gst")
                        .desired_width(120.0),
                )
                .labelled_by(label.id);
            });
            if self.gst().is_none() {
                crate::ui::note::note(
                    ui,
                    crate::ui::note::NoteKind::Warn,
                    &tr.t("voucher.advtds.gst_missing"),
                );
            }
            let _note = para(
                ui,
                &tr.t("voucher.advtds.with_gst_note"),
                TEXT_META,
                t.text_2,
            );
        }
    }

    /// Draws the card under the narration while it is open; when it is shut and the payment has
    /// an advance with no answers, one line says so. `has_advance` is whether the payment has an
    /// Advance reference.
    pub(crate) fn draw(&mut self, ui: &mut Ui, tr: &Tr, has_advance: bool) {
        if !self.open {
            if has_advance && self.details().is_none() {
                crate::ui::note::note(
                    ui,
                    crate::ui::note::NoteKind::Warn,
                    &tr.t("voucher.advtds.missing_shut"),
                );
            }
            return;
        }
        crate::ui::card::card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let t = tokens(ui);
            ui.label(
                egui::RichText::new(tr.t("voucher.advtds.title"))
                    .font(bold_font(ui, 15.0))
                    .color(t.text),
            );
            ui.add_space(6.0);
            self.draw_fields(ui, tr);
            ui.add_space(6.0);
            let _help = para(ui, &tr.t("voucher.advtds.help"), TEXT_META, t.text_2);
            if !has_advance {
                crate::ui::note::note(
                    ui,
                    crate::ui::note::NoteKind::Info,
                    &tr.t("voucher.advtds.no_reference"),
                );
            } else if self.details().is_none() {
                crate::ui::note::note(
                    ui,
                    crate::ui::note::NoteKind::Warn,
                    &tr.t("voucher.advtds.missing"),
                );
            }
        });
    }
}

impl VoucherEntryScreen {
    /// Draws the card under the narration of a payment; another kind of voucher has none.
    pub(super) fn draw_advance_tds_card(&mut self, ui: &mut Ui) {
        if self.advance_tds_applies() {
            self.advance_tds_card.draw(ui, &self.tr, true);
        }
    }

    /// The party ledger of the payment's Advance reference, when it is a chosen ledger.
    fn advance_party(&self) -> Option<LedgerId> {
        self.draft
            .rows
            .iter()
            .find(|row| {
                super::refs::typed_refs(row).any(|r| {
                    crate::screens::item_invoice::BillRow::parse_kind(&r.kind_text)
                        == Some(ledgerly_model::BillRefKind::Advance)
                })
            })
            .and_then(|row| match row.ledger.as_ref() {
                Some(super::draft::LedgerRef::Chosen(id)) => Some(*id),
                Some(super::draft::LedgerRef::Pending(_)) | None => None,
            })
    }

    /// Whether this is a payment with an Advance reference to a deductee, in a company with TDS.
    pub(super) fn advance_tds_applies(&self) -> bool {
        self.draft.kind == super::kind::EntryKind::Payment
            && self
                .advance_tds_card
                .applies(self.tds_card.tds_on(), self.advance_party())
    }

    /// Asks the engine which ledgers are deductees; `true` while a call is out.
    pub(super) fn drive_advance_tds(&mut self, worker: &ApiWorker) -> bool {
        self.advance_tds_card.drive(worker, self.tds_card.tds_on())
    }

    /// The extra field the payment keeps: its name and the answers' text, when this is a payment
    /// with an advance and both answers are given.
    pub(super) fn advance_tds_mark(&self) -> Option<(String, String)> {
        if self.draft.kind != super::kind::EntryKind::Payment || !self.has_advance_ref() {
            return None;
        }
        let card = &self.advance_tds_card;
        let text = card.details()?.to_text_with_gst(card.gst()).ok()?;
        Some((ledgerly_api::tds::voucher::ADVANCE_TDS_KEY.to_owned(), text))
    }

    /// Alt+J on a payment: shows or hides the card.
    pub fn toggle_advance_tds_card(&mut self) {
        if self.advance_tds_applies() {
            self.advance_tds_card.toggle();
        }
    }

    /// Picks the nature of payment of the advance.
    pub fn set_advance_tds_nature(&mut self, nature: TdsNature) {
        self.advance_tds_card.nature = Some(nature);
    }

    /// Says whether the amount of the advance has GST in it.
    pub fn set_advance_tds_includes_gst(&mut self, includes_gst: bool) {
        self.advance_tds_card.includes_gst = Some(includes_gst);
    }

    /// Types the GST in the advance that the agreement shows separately.
    pub fn set_advance_tds_gst(&mut self, rupees: &str) {
        rupees.clone_into(&mut self.advance_tds_card.gst_text);
    }
}
