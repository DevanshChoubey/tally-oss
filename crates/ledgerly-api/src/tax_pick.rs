//! Which tax ledger takes each tax head of an invoice (round s77).
//!
//! Many companies keep a separate input and an output ledger for each head ("Input CGST" and
//! "Output CGST"), often brought over from the other program. The product the app follows has the
//! user select the tax ledgers on every sales and purchase voucher: "Select the applicable tax
//! ledgers and the Cess ledger, if required. Local sales: Select the CGST and SGST/UTGST ledgers.
//! Interstate sales: Select the IGST ledger."
//! (<https://help.tallysolutions.com/tally-prime/gst-regular-sales/gst-sales-tally/>, read
//! 2026-12-20), and likewise "Select the CGST and SGST ledgers" and "Select the IGST ledger" on a
//! purchase (<https://help.tallysolutions.com/tally-prime/gst-purchase/gst-purchases-tally/>, read
//! 2026-12-20). Neither page says the product fills the ledgers in or remembers them, and the
//! page on setting up tax ledgers (<https://help.tallysolutions.com/set-up-tax-ledgers-for-gst/>,
//! read 2026-12-20) says nothing of input or output. So the books never guess "input" or "output"
//! from a ledger's name: when one ledger fits a head it is used as before, and when several fit
//! the entry must say which.
//!
//! * [`TaxLedgerPicks`] is the choice, a ledger per head, given with the entry.
//! * [`Api::tax_ledger_questions`](crate::Api::tax_ledger_questions) lists the heads of a draft
//!   that still need a choice, each with its candidates, so a screen can ask.
//! * [`saved_tax_picks`] reads the ledgers a saved voucher was posted with, so altering it keeps
//!   them.

use ledgerly_core::{LedgerId, Rate};
use ledgerly_model::{Masters, TaxLedgerKind, Voucher};

use crate::voucher_gst::is_gst_head;

/// The tax ledger chosen for each head of an invoice; `None` leaves the head to the books' own
/// rule (the only ledger of the kind, or the one fixed to the head's rate).
///
/// A chosen ledger must be of the head's kind and, when it is fixed to a rate, of the rate of
/// every line of that head; otherwise the invoice is refused with the reason.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TaxLedgerPicks {
    /// The CGST ledger.
    pub cgst: Option<LedgerId>,
    /// The SGST ledger.
    pub sgst: Option<LedgerId>,
    /// The UTGST ledger.
    pub utgst: Option<LedgerId>,
    /// The IGST ledger.
    pub igst: Option<LedgerId>,
    /// The cess ledger.
    pub cess: Option<LedgerId>,
}

impl TaxLedgerPicks {
    /// The ledger chosen for `kind`. A kind that is not a GST head has none.
    #[must_use]
    pub fn of(&self, kind: TaxLedgerKind) -> Option<LedgerId> {
        match kind {
            TaxLedgerKind::Cgst => self.cgst,
            TaxLedgerKind::Sgst => self.sgst,
            TaxLedgerKind::Utgst => self.utgst,
            TaxLedgerKind::Igst => self.igst,
            TaxLedgerKind::Cess => self.cess,
            TaxLedgerKind::Tds | TaxLedgerKind::Tcs | TaxLedgerKind::Other => None,
        }
    }

    /// These picks with `ledger` chosen for `kind` (`None` clears it). A kind that is not a GST
    /// head is left as it is.
    #[must_use]
    pub fn with(mut self, kind: TaxLedgerKind, ledger: Option<LedgerId>) -> Self {
        match kind {
            TaxLedgerKind::Cgst => self.cgst = ledger,
            TaxLedgerKind::Sgst => self.sgst = ledger,
            TaxLedgerKind::Utgst => self.utgst = ledger,
            TaxLedgerKind::Igst => self.igst = ledger,
            TaxLedgerKind::Cess => self.cess = ledger,
            TaxLedgerKind::Tds | TaxLedgerKind::Tcs | TaxLedgerKind::Other => {}
        }
        self
    }

    /// `true` when no head has a choice.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// One ledger that could take a head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxLedgerCandidate {
    /// The ledger.
    pub id: LedgerId,
    /// Its name.
    pub name: String,
    /// The rate it is fixed to, `None` for a ledger of any rate.
    pub rate_percent: Option<Rate>,
}

/// A head of a draft invoice that several ledgers fit and no choice was given for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxLedgerQuestion {
    /// The head's kind.
    pub kind: TaxLedgerKind,
    /// The head as the screen words it: `CGST`, `SGST`, `UTGST`, `IGST`.
    pub head: String,
    /// The ledgers that fit every line of the head, in the order of their ids.
    pub candidates: Vec<TaxLedgerCandidate>,
}

/// The ledgers `v` was saved with: for each head, the one ledger its tax lines post to, when
/// leaving it out would let a later recomputation take another one (several ledgers of the kind
/// and the saved one is not told apart by its rate). A head posted to two ledgers (one per rate)
/// has no pick: the rate chooses.
#[must_use]
pub fn saved_tax_picks(masters: &Masters, v: &Voucher) -> TaxLedgerPicks {
    let mut picks = TaxLedgerPicks::default();
    for kind in [
        TaxLedgerKind::Cgst,
        TaxLedgerKind::Sgst,
        TaxLedgerKind::Utgst,
        TaxLedgerKind::Igst,
        TaxLedgerKind::Cess,
    ] {
        let mut used: Vec<LedgerId> = Vec::new();
        for line in v.ledger_lines.iter() {
            let is_kind = masters
                .ledgers
                .get(&line.ledger)
                .and_then(|l| l.tax)
                .is_some_and(|t| t.kind == kind && is_gst_head(t.kind));
            if is_kind && !used.contains(&line.ledger) {
                used.push(line.ledger);
            }
        }
        let [only] = used.as_slice() else {
            continue;
        };
        let rate = masters
            .ledgers
            .get(only)
            .and_then(|l| l.tax)
            .and_then(|t| t.rate_percent);
        let of_kind = masters
            .ledgers
            .values()
            .filter(|l| l.tax.is_some_and(|t| t.kind == kind));
        let rivals = of_kind
            .filter(|l| l.id != *only)
            .filter(|l| {
                l.tax
                    .is_some_and(|t| rate.is_none() || t.rate_percent == rate)
            })
            .count();
        if rivals > 0 {
            picks = picks.with(kind, Some(*only));
        }
    }
    picks
}
