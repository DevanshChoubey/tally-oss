//! The expiry of a batch on a voucher's line (round s111): one typed as a shelf life, and the note
//! on goods sold from a batch whose recorded expiry has passed.
//!
//! # A shelf life
//!
//! The expiry of a new batch is a date, or a period after its manufacturing date such as "3 months"
//! ([`ledgerly_model::shelf_life`], with its sources). Enter in the box replaces the period by the
//! date it comes to, so the date is seen before anything is saved, and the date is what is saved.
//!
//! # An expired batch
//!
//! The product's stock item has a setting for it, "Use expired batches during voucher entry"
//! (<https://help.tallysolutions.com/download-sample-excel-files-with-data-for-import/>, read
//! 2026-12-25), and its Batch Summary can "identify expired batches"
//! (<https://help.tallysolutions.com/batch-summary/>, read 2026-12-25); no current page says what
//! voucher entry does. So nothing is refused here: a sale or a delivery note says which expiry date
//! is recorded for the batch when that date is before the voucher's. Goods sent back to a supplier
//! or moved between godowns are not sold, and say nothing. Whether goods may still be sold on the
//! recorded date itself is not decided here either: that day says nothing.

use egui::Ui;
use ledgerly_core::{BatchId, Date};
use ledgerly_model::Masters;
use ledgerly_model::shelf_life::ShelfLife;

use crate::screens::item_invoice::parse_full_date;
use crate::theme::TEXT_META;
use crate::ui::{para_text, tokens};

/// The expiry date `expiry_text` gives a new batch: empty for none, a date, or a period after
/// `mfg_text`.
///
/// # Errors
/// A reason in words for any other text, a period with no manufacturing date to count from, or a
/// period that ends on a day its month does not have.
pub fn expiry_date(mfg_text: &str, expiry_text: &str) -> Result<Option<Date>, String> {
    let Some(period) = ShelfLife::parse(expiry_text) else {
        return parse_full_date(expiry_text);
    };
    let mfg = parse_full_date(mfg_text)
        .map_err(|_| crate::i18n::t("s111.batch.no_mfg"))?
        .ok_or_else(|| crate::i18n::t("s111.batch.no_mfg"))?;
    period.expiry(mfg).map(Some)
}

/// Replaces a period in `expiry_text` by the date it comes to, as `DD-MM-YYYY`. Any other text, and
/// a period that cannot be worked out, stay as typed: saving says what is wrong.
pub fn settle(mfg_text: &str, expiry_text: &mut String) {
    if ShelfLife::parse(expiry_text).is_none() {
        return;
    }
    if let Ok(Some(date)) = expiry_date(mfg_text, expiry_text) {
        *expiry_text = format!(
            "{:02}-{:02}-{:04}",
            date.day(),
            u8::from(date.month()),
            date.year()
        );
    }
}

/// A sentence for each batch of `batches` whose recorded expiry date is before `on`, the date of a
/// voucher that sells from it; each batch once.
#[must_use]
pub fn past_expiry(
    masters: &Masters,
    batches: impl IntoIterator<Item = BatchId>,
    on: Date,
) -> Vec<String> {
    let mut seen: Vec<BatchId> = Vec::new();
    let mut out = Vec::new();
    for id in batches {
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        let Some((batch, expiry)) = masters
            .batches
            .get(&id)
            .and_then(|b| Some((b, b.expiry.filter(|e| *e < on)?)))
        else {
            continue;
        };
        out.push(crate::i18n::tf(
            "s111.batch.past_expiry",
            &[
                ("batch", batch.name.as_str()),
                ("item", &masters.item_name(batch.item)),
                ("date", &crate::ui::format::date(expiry)),
            ],
        ));
    }
    out
}

/// Draws the sentences of [`past_expiry`], if there are any.
pub(crate) fn draw(ui: &mut Ui, said: &[String]) {
    let color = tokens(ui).warn;
    for line in said {
        ui.label(para_text(line, TEXT_META, color));
    }
}
