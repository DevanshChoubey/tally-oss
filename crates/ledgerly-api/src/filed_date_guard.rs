//! What stops an invoice or note of a filed GSTR-1 from being moved into another return: dated in
//! another period, or given to another GSTIN of the company (round s110).
//!
//! The portal holds the document in the period it was filed in. An amendment changes its details in
//! a later return but no source read lets one move it to another period, and the return of the new
//! period would report the same supply, and its tax, a second time ([`ledgerly_gst::gstr1_amend`]
//! has the sources). A small consumer sale has no row of its own: Table 10 lowers the total it was
//! filed in, so it may move.

use ledgerly_core::{Period, Unsupported};
use ledgerly_gst::gstr1::reported_on;
use ledgerly_gst::gstr1_amend::FiledGstr1;
use ledgerly_model::Books;

use crate::command::Command;
use crate::error::ApiError;
use crate::facade::Api;

impl Api {
    /// The refusal of an alteration that takes a filed document out of its return period, or
    /// `None`.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the audit log cannot be read; [`ApiError::BadSetting`] for a
    /// record of a filed return this build cannot read.
    pub(crate) fn filed_date_guard(
        &self,
        cmd: &Command,
        books: &Books,
    ) -> Result<Option<Unsupported>, ApiError> {
        let Command::AlterVoucher(after) = cmd else {
            return Ok(None);
        };
        let Some(before) = books.vouchers.get(&after.id) else {
            return Ok(None);
        };
        let (was, now) = (reported_on(before), reported_on(after));
        let moved_to = after.rare.gst_registration.as_ref();
        if was == now && moved_to == before.rare.gst_registration.as_ref() {
            return Ok(None);
        }
        let filed = self.all_gstr1_filed()?;
        // The period it has to stay in: the return's own, or, for a document that went in a later
        // return as a late one (round s111), the period it belongs to.
        let held_to = |f: &FiledGstr1| {
            let late = f.amendments.late.iter();
            let own = f.tables.documents.iter().any(|d| d.voucher == before.id);
            own.then_some(f.period).or_else(|| {
                late.filter(|l| l.document.voucher == before.id)
                    .map(|l| l.period)
                    .next()
            })
        };
        let leaves = |f: &FiledGstr1, period: Period| {
            period.contains(was)
                && (!period.contains(now) || moved_to.is_some_and(|g| *g != f.gstin))
        };
        Ok(filed
            .iter()
            .find_map(|f| held_to(f).filter(|p| leaves(f, *p)).map(|p| (f, p)))
            .map(|(f, stays)| Unsupported {
                what: "moving a filed invoice or note to another return".to_owned(),
                reason: format!(
                    "voucher {} was filed in GSTR-1 of {} for {} to {}, and another return would \
                     report it a second time; keep its date in {} to {} and its GSTIN, or \
                     cancel it and correct the portal, or withdraw the record if that return was not filed",
                    before
                        .number
                        .as_deref()
                        .map_or_else(|| format!("id {}", before.id.0), str::to_owned),
                    f.gstin,
                    f.period.from(),
                    f.period.to(),
                    stays.from(),
                    stays.to()
                ),
            }))
    }
}
