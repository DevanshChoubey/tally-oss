//! The marked reverse-charge journals and payments of a return month, for one GSTIN (round s111).
//!
//! CGST Act s.25(4): each registration of one person is a distinct person
//! (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-21), so the tax on
//! reverse charge is the liability of the registration the purchase belongs to, and is raised and
//! paid by it. The mark on a voucher says the month; the GSTIN is the one the voucher records
//! ([`ledgerly_model::registration_for`]), as for every voucher with a line on a GST ledger.

use ledgerly_core::{DrCr, Gstin, LedgerId, Paise};
use ledgerly_gst::GstError;
use ledgerly_gst::gstr3b::Gstr3bTaxAmounts;
use ledgerly_model::{Books, Company, Voucher, VoucherStatus, registration_for};

use crate::rcm_journal::{HEADS, Head, RCM_ADJUSTMENT_KEY, RCM_PAYMENT_KEY, get, set};

/// Whether a voucher of this status is in the books for the sums (as GSTR-3B counts).
fn counted(status: VoucherStatus) -> bool {
    match status {
        VoucherStatus::Regular | VoucherStatus::PostDated => true,
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    }
}

/// The GSTIN to keep the figures of: `None` for a company with one GSTIN or none, whose vouchers
/// are all of it.
///
/// # Errors
/// The words for a company with several when `given` is none of them.
pub(crate) fn chosen_gstin<'a>(
    company: &'a Company,
    given: Option<&Gstin>,
) -> Result<Option<&'a Gstin>, String> {
    if company.registrations.len() < 2 {
        return Ok(None);
    }
    let Some(given) = given else {
        return Err(
            "the company has several GSTINs, each with its own tax; choose the GSTIN it is for"
                .to_owned(),
        );
    };
    company
        .registrations
        .iter()
        .map(|r| &r.gstin)
        .find(|own| *own == given)
        .map(Some)
        .ok_or_else(|| format!("{given} is not a registration of the company"))
}

/// The marked vouchers of one return month and one GSTIN.
pub(crate) struct Marked<'a> {
    books: &'a Books,
    journals: Vec<&'a Voucher>,
    payments: Vec<&'a Voucher>,
}

impl<'a> Marked<'a> {
    /// Those of `month` (`YYYY-MM`) that belong to `own`, all of them when it is `None`.
    ///
    /// # Errors
    /// The words that name a marked voucher which records no GSTIN in a company with several.
    pub(crate) fn of(books: &'a Books, own: Option<&Gstin>, month: &str) -> Result<Self, String> {
        let mut out = Self {
            books,
            journals: Vec::new(),
            payments: Vec::new(),
        };
        for v in books.vouchers.values().filter(|v| counted(v.status)) {
            let marks = v.rare.extra.as_map();
            let is = |key: &str| marks.get(key).is_some_and(|m| m == month);
            let (journal, payment) = (is(RCM_ADJUSTMENT_KEY), is(RCM_PAYMENT_KEY));
            if !journal && !payment {
                continue;
            }
            if let Some(own) = own {
                let of = registration_for(&books.company, v).map_err(|e| e.to_string())?;
                if of.gstin != *own {
                    continue;
                }
            }
            if journal {
                out.journals.push(v);
            }
            if payment {
                out.payments.push(v);
            }
        }
        Ok(out)
    }

    /// What the journals raise: their credit lines on the tax ledgers.
    pub(crate) fn raised(&self) -> Result<Gstr3bTaxAmounts, GstError> {
        self.sum(&self.journals, DrCr::Cr)
    }

    /// What the payments paid: their debit lines on the tax ledgers.
    pub(crate) fn paid(&self) -> Result<Gstr3bTaxAmounts, GstError> {
        self.sum(&self.payments, DrCr::Dr)
    }

    fn head_of(&self, ledger: LedgerId) -> Option<Head> {
        let ledger = self.books.masters.ledgers.get(&ledger)?;
        Head::of_kind(ledger.tax?.kind)
    }

    fn sum(&self, vouchers: &[&Voucher], side: DrCr) -> Result<Gstr3bTaxAmounts, GstError> {
        let mut sum = Gstr3bTaxAmounts::default();
        let lines = vouchers.iter().flat_map(|v| &v.ledger_lines);
        for line in lines.filter(|l| l.amount.side == side) {
            if let Some(head) = self.head_of(line.ledger) {
                let total: Paise = get(&sum, head).checked_add(line.amount.amount)?;
                set(&mut sum, head, total);
            }
        }
        Ok(sum)
    }

    /// The ledgers the journals credit for `head`, in the order of their ids.
    pub(crate) fn raised_ledgers(&self, head: Head) -> Vec<LedgerId> {
        let mut out: Vec<LedgerId> = self
            .journals
            .iter()
            .flat_map(|v| &v.ledger_lines)
            .filter(|l| l.amount.side == DrCr::Cr && self.head_of(l.ledger) == Some(head))
            .map(|l| l.ledger)
            .collect();
        out.sort();
        out.dedup();
        out
    }
}

/// `a - b` per head, or the first head where `b` is more than `a`.
pub(crate) fn minus(
    a: &Gstr3bTaxAmounts,
    b: &Gstr3bTaxAmounts,
) -> Result<Result<Gstr3bTaxAmounts, Head>, GstError> {
    let mut out = Gstr3bTaxAmounts::default();
    for head in HEADS {
        let (x, y) = (get(a, head), get(b, head));
        if y > x {
            return Ok(Err(head));
        }
        set(&mut out, head, x.checked_sub(y)?);
    }
    Ok(Ok(out))
}
