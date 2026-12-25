//! The dialog's questions about TDS on a voucher made from a bank line (round s111).
//! For a payment made with tax taken off before the bill came, the amount
//! before TDS, the nature of payment, the GST in it and the reference the bill will be set
//! against. They are those of Alt+J on a payment. The engine works the tax out and saves the
//! payment only when what is left is what the bank paid
//! ([`ledgerly_api::Api::voucher_from_bank_line_with_tds`]).

use egui::Ui;
use ledgerly_api::BankLineTds;
use ledgerly_api::tds::rules::TdsNature;
use ledgerly_api::tds::voucher::AdvanceTds;
use ledgerly_core::Paise;

use crate::i18n::Tr;
use crate::screens::masters::parse_rupees;
use crate::screens::voucher_entry::ADVANCE_NATURES;
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::a11y::show_focused;
use crate::ui::{para, para_text, tokens};

/// What the dialog holds about TDS.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct TdsPart {
    /// The person said TDS was taken off the payment.
    pub(super) on: bool,
    pub(super) nature: Option<TdsNature>,
    /// The amount before TDS, as typed.
    pub(super) gross: String,
    /// The Advance reference.
    pub(super) reference: String,
    pub(super) includes_gst: bool,
    /// The GST in the amount, as typed.
    pub(super) gst: String,
}

impl TdsPart {
    /// What is typed: `None` when no TDS was taken off, or the text key of what is missing.
    pub(super) fn read(&self) -> Result<Option<BankLineTds>, &'static str> {
        if !self.on {
            return Ok(None);
        }
        let amount = |text: &str| {
            parse_rupees("amount", text)
                .ok()
                .filter(|p: &Paise| p.get() > 0)
        };
        let gross = amount(&self.gross).ok_or("bank.voucher.tds.need_gross")?;
        let nature = self.nature.ok_or("bank.voucher.tds.need_nature")?;
        if self.reference.trim().is_empty() {
            return Err("bank.voucher.tds.need_reference");
        }
        let gst = if self.includes_gst {
            Some(amount(&self.gst).ok_or("voucher.advtds.gst_missing")?)
        } else {
            None
        };
        Ok(Some(BankLineTds {
            answers: AdvanceTds {
                nature,
                includes_gst: self.includes_gst,
            },
            gst,
            gross,
            reference: self.reference.trim().to_owned(),
        }))
    }

    /// Draws the box to tick and, once ticked, the questions.
    pub(super) fn draw(&mut self, ui: &mut Ui, tr: &Tr) {
        let t = tokens(ui);
        let on = ui.checkbox(&mut self.on, tr.t("bank.voucher.tds.on"));
        show_focused(&on);
        if !self.on {
            return;
        }
        ui.add_space(4.0);
        let line = |ui: &mut Ui, key: &str, value: &mut String| {
            let label = tr.t(key);
            para(ui, &label, TEXT_META, t.text_2);
            let _field = crate::ui::a11y::text_edit(
                ui,
                &label,
                crate::ui::form::line(value).desired_width(200.0),
            );
        };
        line(ui, "bank.voucher.tds.gross", &mut self.gross);
        line(ui, "bank.voucher.tds.reference", &mut self.reference);
        ui.label(para_text(
            &tr.t("voucher.advtds.nature"),
            TEXT_BODY,
            t.text_2,
        ));
        ui.horizontal_wrapped(|ui| {
            for nature in ADVANCE_NATURES {
                let pick = ui.radio_value(&mut self.nature, Some(nature), tr.lit(nature.label()));
                show_focused(&pick);
            }
        });
        let gst = ui.checkbox(&mut self.includes_gst, tr.t("voucher.advtds.with_gst"));
        show_focused(&gst);
        if self.includes_gst {
            line(ui, "voucher.advtds.gst_shown", &mut self.gst);
        }
        para(ui, &tr.t("bank.voucher.tds.help"), TEXT_META, t.text_3);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_asked_until_the_box_is_ticked_and_then_each_part_is_needed() {
        let mut part = TdsPart::default();
        assert_eq!(part.read(), Ok(None));
        part.on = true;
        assert_eq!(part.read(), Err("bank.voucher.tds.need_gross"));
        "50,000".clone_into(&mut part.gross);
        assert_eq!(part.read(), Err("bank.voucher.tds.need_nature"));
        part.nature = Some(TdsNature::Contractor);
        assert_eq!(part.read(), Err("bank.voucher.tds.need_reference"));
        " ADV-1 ".clone_into(&mut part.reference);
        let answers = AdvanceTds {
            nature: TdsNature::Contractor,
            includes_gst: false,
        };
        assert_eq!(
            part.read(),
            Ok(Some(BankLineTds {
                answers,
                gst: None,
                gross: Paise::new(5_000_000),
                reference: "ADV-1".to_owned(),
            }))
        );
        part.includes_gst = true;
        assert_eq!(part.read(), Err("voucher.advtds.gst_missing"));
    }
}
