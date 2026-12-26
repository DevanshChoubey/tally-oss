//! Alt+J on a Receipt: the GST details of an advance (mock `receipt.advance-details`,
//! `receipt.advance-goods`, `receipt.advance-rate-unknown`, `receipt.advance-missing`).
//!
//! A receipt with an Advance bill reference holds money for a supply not yet invoiced, and the
//! return needs three facts the receipt does not: goods or services, the rate, and the place of
//! supply. The card asks them and the receipt keeps them (`ledgerly_api::ADVANCE_KEY`). The
//! amount received is taken to include the tax, as the accounting product's help has it for an
//! advance (<https://help.tallysolutions.com/advances-received/>, "Advance Amount, which includes
//! GST"). Nothing is worked out here: GSTR-1 and GSTR-3B do that from what is kept.
//!
//! Round s111: the card also asks what the receipt voucher of rule 50 prints and nothing else needs:
//! the description of the goods or services, and for an advance that bears no tax on receipt the rate
//! of the goods and the place of supply. All are optional here; the voucher does not print without
//! them and names the one missing.
//!
//! With no details entered, the card (and a line under the narration when it is shut) says what is
//! missing and what it means for the return; the receipt can still be saved.

use egui::Ui;
use ledgerly_api::{
    ADVANCE_DESCRIPTION_KEY, ADVANCE_GOODS_RATE_KEY, ADVANCE_KEY, ADVANCE_PLACE_KEY,
    AdvanceDetails, AdvanceRate,
};
use ledgerly_core::{Decimal, StateCode};
use ledgerly_model::Voucher;

use super::state::VoucherEntryScreen;
use crate::i18n::Tr;
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::{bold_font, para, para_text, tokens};

/// Goods or services.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AdvanceSupply {
    /// An advance for services.
    #[default]
    Services,
    /// An advance for goods.
    Goods,
}

/// How the tax on the advance is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AdvanceTaxChoice {
    /// A rate, typed.
    #[default]
    AtRate,
    /// The rate cannot be told yet.
    NotKnown,
    /// The supply bears no tax.
    NotTaxable,
}

/// The card's state: whether Alt+J opened it and what was typed.
#[derive(Debug, Default)]
pub(crate) struct AdvanceCard {
    open: bool,
    supply: AdvanceSupply,
    tax: AdvanceTaxChoice,
    rate_text: String,
    place_text: String,
    /// The description of the goods or services (round s111).
    description: String,
}

/// A place of supply typed as a state name or as its code.
fn read_place(text: &str) -> Option<StateCode> {
    let typed = text.trim();
    if let Ok(code) = typed.parse::<u8>() {
        return StateCode::new(code).ok();
    }
    StateCode::all().find(|s| s.name().eq_ignore_ascii_case(typed))
}

/// A rate typed as a number above 0 and below 100.
fn read_rate(text: &str) -> Option<Decimal> {
    let rate = text.trim().parse::<Decimal>().ok()?;
    (rate > Decimal::ZERO && rate < Decimal::ONE_HUNDRED).then_some(rate)
}

impl AdvanceCard {
    /// Whether the card is on screen.
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Alt+J: opens the card, or closes it.
    pub(crate) fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// What the card holds as details, or the i18n key of what is missing.
    pub(crate) fn details(&self) -> Result<AdvanceDetails, &'static str> {
        match (self.supply, self.tax) {
            (AdvanceSupply::Goods, _) => Ok(AdvanceDetails::Goods),
            (AdvanceSupply::Services, AdvanceTaxChoice::NotTaxable) => {
                Ok(AdvanceDetails::NotTaxable)
            }
            (AdvanceSupply::Services, AdvanceTaxChoice::NotKnown) => self.services(None),
            (AdvanceSupply::Services, AdvanceTaxChoice::AtRate) => {
                let rate = read_rate(&self.rate_text).ok_or("voucher.advance.bad_rate")?;
                self.services(Some(rate))
            }
        }
    }

    /// Services with `rate` (`None`: not known) and the typed place.
    fn services(&self, rate: Option<Decimal>) -> Result<AdvanceDetails, &'static str> {
        let place = read_place(&self.place_text).ok_or("voucher.advance.bad_place")?;
        Ok(AdvanceDetails::Services {
            rate: rate.map_or(AdvanceRate::NotKnown, AdvanceRate::Percent),
            place,
        })
    }

    /// What is typed for the receipt voucher alone and cannot be read, as an i18n key.
    fn unread(&self) -> Option<&'static str> {
        let typed = |text: &str| !text.trim().is_empty();
        match self.details() {
            Ok(AdvanceDetails::Goods)
                if typed(&self.rate_text) && read_rate(&self.rate_text).is_none() =>
            {
                Some("voucher.advance.bad_rate")
            }
            Ok(AdvanceDetails::Goods | AdvanceDetails::NotTaxable)
                if typed(&self.place_text) && read_place(&self.place_text).is_none() =>
            {
                Some("voucher.advance.bad_place")
            }
            Ok(_) | Err(_) => None,
        }
    }

    /// The extra fields the receipt keeps for whole details: the details themselves, and what the
    /// receipt voucher prints besides. A blank field is not kept.
    fn marks(&self) -> Vec<(String, String)> {
        let Ok(details) = self.details() else {
            return Vec::new();
        };
        let mut out = vec![(ADVANCE_KEY.to_owned(), details.to_text())];
        let description = self.description.split_whitespace().collect::<Vec<_>>();
        if !description.is_empty() {
            out.push((ADVANCE_DESCRIPTION_KEY.to_owned(), description.join(" ")));
        }
        let goods = details == AdvanceDetails::Goods;
        if let Some(rate) = read_rate(&self.rate_text).filter(|_| goods) {
            out.push((
                ADVANCE_GOODS_RATE_KEY.to_owned(),
                rate.normalize().to_string(),
            ));
        }
        let untaxed = goods || details == AdvanceDetails::NotTaxable;
        if let Some(place) = read_place(&self.place_text).filter(|_| untaxed) {
            out.push((ADVANCE_PLACE_KEY.to_owned(), place.get().to_string()));
        }
        out
    }

    /// Takes the details a saved receipt keeps, so an alteration shows them.
    pub(crate) fn load(&mut self, stored: &Voucher) {
        let kept = |key: &str| stored.rare.extra.get(key).cloned().unwrap_or_default();
        self.description = kept(ADVANCE_DESCRIPTION_KEY);
        self.rate_text = kept(ADVANCE_GOODS_RATE_KEY);
        let place = kept(ADVANCE_PLACE_KEY);
        self.place_text = read_place(&place).map_or(place, |s| s.name().to_owned());
        let Some(text) = stored.rare.extra.get(ADVANCE_KEY) else {
            return;
        };
        match AdvanceDetails::parse(text) {
            Ok(AdvanceDetails::Goods) => self.supply = AdvanceSupply::Goods,
            Ok(AdvanceDetails::NotTaxable) => self.tax = AdvanceTaxChoice::NotTaxable,
            Ok(AdvanceDetails::Services { rate, place }) => {
                match rate {
                    AdvanceRate::Percent(p) => {
                        self.tax = AdvanceTaxChoice::AtRate;
                        self.rate_text = p.normalize().to_string();
                    }
                    AdvanceRate::NotKnown => self.tax = AdvanceTaxChoice::NotKnown,
                }
                place.name().clone_into(&mut self.place_text);
            }
            // Text this screen did not write: the card starts empty and the return refuses it.
            Err(_) => {}
        }
    }

    /// The rows of the card: goods or services, then the tax and the place.
    fn draw_fields(&mut self, ui: &mut Ui, tr: &Tr) {
        let t = tokens(ui);
        ui.horizontal(|ui| {
            ui.label(para_text(
                &tr.t("voucher.advance.supply"),
                TEXT_BODY,
                t.text_2,
            ));
            let _services = ui.radio_value(
                &mut self.supply,
                AdvanceSupply::Services,
                tr.t("voucher.advance.services"),
            );
            let _goods = ui.radio_value(
                &mut self.supply,
                AdvanceSupply::Goods,
                tr.t("voucher.advance.goods"),
            );
        });
        ui.horizontal(|ui| {
            let label = tr.t("voucher.advance.description");
            ui.label(para_text(&label, TEXT_BODY, t.text_2));
            let edit = egui::TextEdit::singleline(&mut self.description);
            let _description = crate::ui::a11y::text_edit(ui, &label, edit);
        });
        if self.supply == AdvanceSupply::Goods {
            let _help = para(ui, &tr.t("voucher.advance.help_goods"), TEXT_META, t.text_2);
            self.draw_rate(ui, tr);
            self.draw_place(ui, tr);
            return;
        }
        ui.horizontal(|ui| {
            ui.label(para_text(&tr.t("voucher.advance.tax"), TEXT_BODY, t.text_2));
            for (choice, key) in [
                (AdvanceTaxChoice::AtRate, "voucher.advance.at_rate"),
                (AdvanceTaxChoice::NotKnown, "voucher.advance.not_known"),
                (AdvanceTaxChoice::NotTaxable, "voucher.advance.not_taxable"),
            ] {
                let _pick = ui.radio_value(&mut self.tax, choice, tr.t(key));
            }
        });
        match self.tax {
            AdvanceTaxChoice::AtRate => self.draw_rate(ui, tr),
            AdvanceTaxChoice::NotKnown => {
                let _help = para(
                    ui,
                    &tr.t("voucher.advance.help_unknown"),
                    TEXT_META,
                    t.text_2,
                );
            }
            AdvanceTaxChoice::NotTaxable => {
                let _help = para(ui, &tr.t("voucher.advance.help_none"), TEXT_META, t.text_2);
            }
        }
        self.draw_place(ui, tr);
    }

    fn draw_rate(&mut self, ui: &mut Ui, tr: &Tr) {
        let t = tokens(ui);
        ui.horizontal(|ui| {
            ui.label(para_text(
                &tr.t("voucher.advance.rate"),
                TEXT_BODY,
                t.text_2,
            ));
            let _rate = ui.text_edit_singleline(&mut self.rate_text);
        });
    }

    fn draw_place(&mut self, ui: &mut Ui, tr: &Tr) {
        let t = tokens(ui);
        ui.horizontal(|ui| {
            ui.label(para_text(
                &tr.t("voucher.advance.place"),
                TEXT_BODY,
                t.text_2,
            ));
            let _place = ui.text_edit_singleline(&mut self.place_text);
        });
        let _hint = para(ui, &tr.t("voucher.advance.place_hint"), TEXT_META, t.text_3);
    }

    /// Draws the card under the narration while it is open; when it is shut and the receipt has an
    /// advance with no details, one line says so. `has_advance` is whether the receipt has an
    /// Advance reference.
    pub(crate) fn draw(&mut self, ui: &mut Ui, tr: &Tr, has_advance: bool) {
        if !self.open {
            if has_advance && self.details().is_err() {
                crate::ui::note::note(
                    ui,
                    crate::ui::note::NoteKind::Warn,
                    &tr.t("voucher.advance.missing_shut"),
                );
            }
            return;
        }
        crate::ui::card::card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let t = tokens(ui);
            ui.label(
                egui::RichText::new(tr.t("voucher.advance.title"))
                    .font(bold_font(ui, 15.0))
                    .color(t.text),
            );
            ui.add_space(6.0);
            self.draw_fields(ui, tr);
            ui.add_space(6.0);
            let _includes = para(ui, &tr.t("voucher.advance.includes"), TEXT_META, t.text_2);
            let _prints = para(ui, &tr.t("voucher.advance.prints"), TEXT_META, t.text_2);
            if let Some(key) = self.unread() {
                crate::ui::note::note(ui, crate::ui::note::NoteKind::Warn, &tr.t(key));
            }
            if !has_advance {
                crate::ui::note::note(
                    ui,
                    crate::ui::note::NoteKind::Info,
                    &tr.t("voucher.advance.no_reference"),
                );
            } else if let Err(key) = self.details() {
                crate::ui::note::note(ui, crate::ui::note::NoteKind::Warn, &tr.t(key));
                crate::ui::note::note(
                    ui,
                    crate::ui::note::NoteKind::Warn,
                    &tr.t("voucher.advance.missing"),
                );
            }
        });
    }
}

impl VoucherEntryScreen {
    /// Draws the card under the narration of a receipt; another kind of voucher has none.
    pub(super) fn draw_advance_card(&mut self, ui: &mut Ui) {
        if self.draft.kind == super::kind::EntryKind::Receipt {
            let has_advance = self.has_advance_ref();
            self.advance_card.draw(ui, &self.tr, has_advance);
        }
    }

    /// Whether a line of the draft holds an Advance reference typed in its bill-wise details.
    pub(super) fn has_advance_ref(&self) -> bool {
        self.draft.rows.iter().any(|row| {
            super::refs::typed_refs(row).any(|r| {
                crate::screens::item_invoice::BillRow::parse_kind(&r.kind_text)
                    == Some(ledgerly_model::BillRefKind::Advance)
            })
        })
    }

    /// The extra fields the receipt keeps, each its name and text, when this is a receipt with an
    /// advance and the card holds whole details.
    pub(super) fn advance_marks(&self) -> Vec<(String, String)> {
        if self.draft.kind != super::kind::EntryKind::Receipt || !self.has_advance_ref() {
            return Vec::new();
        }
        self.advance_card.marks()
    }

    /// Alt+J on a receipt: shows or hides the card.
    pub fn toggle_advance_card(&mut self) {
        if self.draft.kind == super::kind::EntryKind::Receipt {
            self.advance_card.toggle();
        }
    }

    /// Picks goods or services for the advance's details.
    pub fn set_advance_supply(&mut self, supply: AdvanceSupply) {
        self.advance_card.supply = supply;
    }

    /// Picks how the tax on the advance is known.
    pub fn set_advance_tax(&mut self, tax: AdvanceTaxChoice) {
        self.advance_card.tax = tax;
    }

    /// Types the rate (percent) of the advance.
    pub fn set_advance_rate_text(&mut self, text: &str) {
        text.clone_into(&mut self.advance_card.rate_text);
    }

    /// Types the description of the goods or services the advance is for.
    pub fn set_advance_description(&mut self, text: &str) {
        text.clone_into(&mut self.advance_card.description);
    }

    /// Types the place of supply of the advance: a state name or its code.
    pub fn set_advance_place_text(&mut self, text: &str) {
        text.clone_into(&mut self.advance_card.place_text);
    }
}

#[cfg(test)]
mod tests {
    use super::{AdvanceCard, AdvanceSupply, AdvanceTaxChoice};

    fn card(supply: AdvanceSupply, tax: AdvanceTaxChoice, rate: &str, place: &str) -> AdvanceCard {
        AdvanceCard {
            open: true,
            supply,
            tax,
            rate_text: rate.to_owned(),
            place_text: place.to_owned(),
            description: " Steel  rods ".to_owned(),
        }
    }

    fn pairs(of: &[(&str, &str)]) -> Vec<(String, String)> {
        of.iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    // derived: rule 50 of the CGST Rules asks a receipt voucher for the description, the rate and the
    // place of supply; an advance for services keeps the last two in its own details, and a supply
    // that is not taxable has no rate. Karnataka is State 29.
    #[test]
    fn the_receipt_keeps_what_its_receipt_voucher_prints() {
        let goods = card(
            AdvanceSupply::Goods,
            AdvanceTaxChoice::AtRate,
            "18",
            "Karnataka",
        );
        assert_eq!(
            goods.marks(),
            pairs(&[
                ("gst.advance", "goods"),
                ("gst.advance.description", "Steel rods"),
                ("gst.advance.goods_rate", "18"),
                ("gst.advance.place", "29"),
            ])
        );
        let services = card(
            AdvanceSupply::Services,
            AdvanceTaxChoice::AtRate,
            "18",
            "29",
        );
        assert_eq!(
            services.marks(),
            pairs(&[
                ("gst.advance", "services;18;29"),
                ("gst.advance.description", "Steel rods"),
            ])
        );
        let exempt = card(
            AdvanceSupply::Services,
            AdvanceTaxChoice::NotTaxable,
            "18",
            "29",
        );
        assert_eq!(
            exempt.marks(),
            pairs(&[
                ("gst.advance", "none"),
                ("gst.advance.description", "Steel rods"),
                ("gst.advance.place", "29"),
            ])
        );
    }

    // derived: the return needs only that the advance is for goods, so a rate or place that cannot be
    // read is said and does not stop the receipt being marked.
    #[test]
    fn a_rate_of_goods_that_cannot_be_read_is_said_and_not_kept() {
        let goods = card(AdvanceSupply::Goods, AdvanceTaxChoice::AtRate, "x", "");
        assert_eq!(goods.unread(), Some("voucher.advance.bad_rate"));
        assert_eq!(
            goods.marks(),
            pairs(&[
                ("gst.advance", "goods"),
                ("gst.advance.description", "Steel rods"),
            ])
        );
        assert_eq!(
            card(AdvanceSupply::Goods, AdvanceTaxChoice::AtRate, "", "").unread(),
            None
        );
    }
}
