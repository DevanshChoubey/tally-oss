//! Eligible input tax credit of a purchase draft.
//!
//! The figure comes from the same rule as GSTR-3B 4(A): `ledgerly_gst::itc::itc_eligibility` per
//! purchase line, with each head's tax summed unrounded over the lines and rounded once to the
//! paisa (see `ledgerly_gst::gstr3b`'s `add_purchase`). A draft cannot know the s.16(2)
//! conditions (the supplier's bill in 2B, receipt of the goods, payment within 180 days), so the
//! figure is the credit that is eligible before those are met. The s.16(4) time limit is applied
//! where the supplier's invoice date alone shows it has passed (30 November after its financial
//! year); an annual return furnished earlier, or a return filed late, is seen in GSTR-3B only.
//! A registration that was cancelled and restored may have longer (s.16(6)), which the draft leaves
//! to GSTR-3B: [`Api::invoice_gst`] then gives no figure for a late invoice.

use ledgerly_core::{
    Decimal, LedgerId, MoneyError, Outcome, Paise, RoundingRule, round_rupees_to_paise,
};
use ledgerly_gst::GstError;
use ledgerly_gst::compute::{GstBreakup, LineSource, LineTax};
use ledgerly_gst::itc::{itc_eligibility, purchase_line_of};
use ledgerly_gst::return_facts::{CreditTiming, ReturnFacts, credit_timing};
use ledgerly_model::{BaseVoucherKind, Books, Taxability, Voucher, registrations_for};

use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::bundled_pack;
use crate::voucher_gst::{EligibleItc, InvoiceGst};

/// Unrounded tax of the four heads over some lines.
#[derive(Default)]
struct Sums {
    cgst: Decimal,
    sgst: Decimal,
    utgst: Decimal,
    igst: Decimal,
}

impl Sums {
    fn add(&mut self, l: &LineTax) -> Result<(), MoneyError> {
        self.cgst = self.cgst.checked_add(l.cgst).ok_or(MoneyError::Overflow)?;
        self.sgst = self.sgst.checked_add(l.sgst).ok_or(MoneyError::Overflow)?;
        self.utgst = self
            .utgst
            .checked_add(l.utgst)
            .ok_or(MoneyError::Overflow)?;
        self.igst = self.igst.checked_add(l.igst).ok_or(MoneyError::Overflow)?;
        Ok(())
    }

    fn rounded(&self) -> Result<Paise, MoneyError> {
        let mut total = Paise::ZERO;
        for head in [self.cgst, self.sgst, self.utgst, self.igst] {
            total = total.checked_add(round_rupees_to_paise(head, RoundingRule::HalfUpToPaise)?)?;
        }
        Ok(total)
    }
}

/// The ledger a taxable line posts to.
fn line_ledger(v: &Voucher, source: LineSource) -> Option<LedgerId> {
    match source {
        LineSource::Inventory { index } => v.inventory_lines.get(index).and_then(|l| l.ledger),
        LineSource::Ledger { ledger } => Some(ledger),
    }
}

/// Whether the supplier's invoice date alone shows the credit of `v` is past its limit.
fn is_late(v: &Voucher) -> bool {
    v.reference_date.is_some_and(|invoice| {
        matches!(
            credit_timing(invoice, v.date, &ReturnFacts::default()),
            Outcome::Value(CreditTiming::Late)
        )
    })
}

impl Api {
    /// `gst` with no credit figure when the invoice of `v` is late and the voucher's own
    /// registration was cancelled and restored: s.16(6) may allow the credit, which GSTR-3B works
    /// out. The cancellation of another of the company's GSTINs gives it nothing (round s110).
    pub(crate) fn credit_after_restoration(
        &self,
        books: &Books,
        v: &Voucher,
        mut gst: InvoiceGst,
    ) -> Result<InvoiceGst, ApiError> {
        if matches!(gst.eligible_itc, Some(Outcome::Value(_))) && is_late(v) {
            let own = match registrations_for(&books.company, v) {
                Ok(own) => own,
                Err(e) => {
                    gst.eligible_itc = Some(Outcome::unsupported(
                        "eligible credit past the s.16(4) time limit",
                        e.to_string(),
                    ));
                    return Ok(gst);
                }
            };
            for r in own {
                let history = self.registration_cancellations(&r.gstin)?;
                if history.iter().any(|c| c.revoked_on.is_some()) {
                    gst.eligible_itc = Some(Outcome::unsupported(
                        "eligible credit past the s.16(4) time limit",
                        "a cancelled registration was restored, which can give more time (CGST Act s.16(6)); GSTR-3B shows whether this credit is available",
                    ));
                }
            }
        }
        Ok(gst)
    }
}

/// The credit of `v`, a purchase whose ledger lines are built; `None` when `v` is not a purchase.
pub(crate) fn eligible_itc(
    books: &Books,
    v: &Voucher,
    breakup: &GstBreakup,
) -> Result<Option<Outcome<EligibleItc>>, GstError> {
    let is_purchase = books
        .masters
        .voucher_types
        .get(&v.type_id)
        .is_some_and(|t| t.base == BaseVoucherKind::Purchase);
    if !is_purchase {
        return Ok(None);
    }
    if v.reverse_charge {
        return Ok(Some(Outcome::unsupported(
            "eligible credit of a reverse-charge purchase",
            "credit under reverse charge follows the payment of the tax, which a draft cannot know",
        )));
    }
    let pack = bundled_pack().map_err(|e| GstError::Pack {
        reason: e.to_string(),
    })?;
    let tos = v.rare.supply_date.unwrap_or(v.date);
    let rules = match pack.for_time_of_supply(tos) {
        Outcome::Value(rules) => rules,
        Outcome::Unsupported(u) => return Ok(Some(Outcome::Unsupported(u))),
    };
    let late = is_late(v);
    let (mut eligible, mut not_claimable) = (Sums::default(), Sums::default());
    for l in &breakup.lines {
        match l.taxability {
            Taxability::Taxable => {}
            Taxability::Exempt | Taxability::NilRated | Taxability::NonGst => continue,
        }
        let Some(ledger) = line_ledger(v, l.source) else {
            return Ok(Some(Outcome::unsupported(
                "eligible credit of a line without a purchase ledger",
                "every line needs the purchase ledger it posts to",
            )));
        };
        let index = match purchase_line_of(v, ledger) {
            Ok(index) => index,
            Err(why) => {
                return Ok(Some(Outcome::unsupported(
                    "eligible credit of a line whose ledger line cannot be told",
                    why,
                )));
            }
        };
        let eligibility = match itc_eligibility(v, index, &books.company, &books.masters, &rules)? {
            Outcome::Value(e) => e,
            Outcome::Unsupported(u) => return Ok(Some(Outcome::Unsupported(u))),
        };
        if eligibility.is_claimable() && !late {
            eligible.add(l)?;
        } else {
            not_claimable.add(l)?;
        }
    }
    Ok(Some(Outcome::Value(EligibleItc {
        eligible: eligible.rounded()?,
        not_claimable: not_claimable.rounded()?,
    })))
}
