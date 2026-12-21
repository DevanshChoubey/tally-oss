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
//! * [`TaxLedgerPicks`] is the choice, a ledger per head and rate, given with the entry.
//! * [`Api::tax_ledger_questions`](crate::Api::tax_ledger_questions) lists the heads and rates of
//!   a draft that several ledgers fit, each with its candidates and the ledger chosen so far, so a
//!   screen can ask. Rates of a head with the same candidates share one question.
//! * [`Api::missing_tax_ledgers`](crate::Api::missing_tax_ledgers) lists the heads no ledger fits
//!   (round s110). The user makes the tax ledgers: "Create the necessary tax ledgers based on your
//!   business transactions" (<https://help.tallysolutions.com/set-up-tax-ledgers-for-gst/>, read
//!   2026-12-21), so a new company has none and nothing adds them by itself; a screen names the
//!   missing ones and may offer to create them.
//! * [`saved_tax_picks`] reads the ledgers a saved voucher was posted with, so altering it keeps
//!   them.

use ledgerly_core::{Decimal, LedgerId, Rate};
use ledgerly_model::{Masters, TaxLedgerKind, Voucher};

use crate::voucher_gst::{candidate_pool, is_gst_head, masters_tax_ledgers};

/// One ledger chosen for a head at one rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaxPick {
    /// The head's kind.
    pub kind: TaxLedgerKind,
    /// The head's own rate in percent (9 for the CGST of an 18% line); `None` answers every rate
    /// of the head.
    pub rate_percent: Option<Decimal>,
    /// The ledger.
    pub ledger: LedgerId,
}

/// The tax ledgers chosen for the heads of an invoice, each for a head and a rate; a head and
/// rate with no pick takes the books' own rule (the only ledger that fits).
///
/// A chosen ledger must be of the head's kind and, when it is fixed to a rate, of the head's rate
/// on every line it takes; otherwise the invoice is refused with the reason.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaxLedgerPicks {
    picks: Vec<TaxPick>,
}

impl TaxLedgerPicks {
    /// The ledger chosen for `kind` at `percent`: the pick for exactly that rate, else the one
    /// for every rate of the head.
    #[must_use]
    pub fn of(&self, kind: TaxLedgerKind, percent: Decimal) -> Option<LedgerId> {
        let exact = self
            .picks
            .iter()
            .find(|p| p.kind == kind && p.rate_percent == Some(percent));
        let any = self
            .picks
            .iter()
            .find(|p| p.kind == kind && p.rate_percent.is_none());
        exact.or(any).map(|p| p.ledger)
    }

    /// These picks with `ledger` chosen for `kind` at `percent`, replacing an earlier pick for the
    /// same head and rate; `None` clears it.
    #[must_use]
    pub fn with(
        mut self,
        kind: TaxLedgerKind,
        percent: Option<Decimal>,
        ledger: Option<LedgerId>,
    ) -> Self {
        self.picks
            .retain(|p| !(p.kind == kind && p.rate_percent == percent));
        if let Some(ledger) = ledger {
            self.picks.push(TaxPick {
                kind,
                rate_percent: percent,
                ledger,
            });
        }
        self
    }

    /// These picks with the answer to `question` (`None` clears it): the ledger is chosen for
    /// every rate the question covers.
    #[must_use]
    pub fn answering(self, question: &TaxLedgerQuestion, ledger: Option<LedgerId>) -> Self {
        question.rates.iter().fold(self, |picks, rate| {
            picks.with(question.kind, Some(*rate), ledger)
        })
    }

    /// The picks as a list.
    #[must_use]
    pub fn picks(&self) -> &[TaxPick] {
        &self.picks
    }

    /// `true` when nothing is chosen.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.picks.is_empty()
    }

    /// The picks the answered `questions` hold: a pick the draft no longer asks about, or one that
    /// is no longer a candidate, is not among them.
    #[must_use]
    pub fn from_questions(questions: &[TaxLedgerQuestion]) -> Self {
        questions
            .iter()
            .fold(Self::default(), |picks, q| picks.answering(q, q.chosen))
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

/// A head of a draft invoice, at one rate or at several that have the same candidates, that
/// several ledgers fit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxLedgerQuestion {
    /// The head's kind.
    pub kind: TaxLedgerKind,
    /// The head as the screen words it: `CGST`, `SGST`, `UTGST`, `IGST`.
    pub head: String,
    /// The head's own rates in percent the question covers, ascending.
    pub rates: Vec<Decimal>,
    /// The ledgers that fit, in the order of their ids (at least two).
    pub candidates: Vec<TaxLedgerCandidate>,
    /// The ledger chosen so far, when it is one of the candidates.
    pub chosen: Option<LedgerId>,
}

/// A tax head of a draft invoice that no ledger of the books can take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingTaxLedger {
    /// The head's kind.
    pub kind: TaxLedgerKind,
    /// The head as the screen words it, which is also the name a new ledger for it takes: `CGST`,
    /// `SGST`, `UTGST`, `IGST`.
    pub head: String,
    /// The head's own rates in percent that have no ledger, ascending.
    pub rates: Vec<Decimal>,
    /// A ledger that already has the head's name but cannot take the head: it has no type of tax,
    /// another one, or a fixed rate this invoice does not have. The user sets that ledger right;
    /// a second one of the same name cannot be created.
    pub same_name: Option<LedgerId>,
}

/// Why an invoice with `missing` heads has no accounting lines, naming each head.
pub(crate) fn missing_reason(missing: &[MissingTaxLedger]) -> String {
    let heads: Vec<&str> = missing.iter().map(|m| m.head.as_str()).collect();
    let mut parts = vec![format!(
        "the books have no tax ledger for {}; create one for each under Duties & Taxes",
        heads.join(" and ")
    )];
    parts.extend(missing.iter().filter(|m| m.same_name.is_some()).map(|m| {
        format!(
            "the ledger `{0}` is there but is not set up to take {0} at this rate, so set its type of tax and clear its fixed rate",
            m.head
        )
    }));
    parts.join("; ")
}

/// The ledgers `v` was saved with, as picks, where the books need them to give the same ledger
/// again: the lines of its stored GST block (ledger, head, rate) when it has one, else the tax
/// lines it was posted with (a ledger fixed to a rate answers that rate; a ledger with none
/// answers the whole head). A head and rate that one ledger already fits alone, or whose saved
/// ledger no longer fits, has no pick.
#[must_use]
pub fn saved_tax_picks(masters: &Masters, v: &Voucher) -> TaxLedgerPicks {
    let ledgers = masters_tax_ledgers(masters);
    let mut picks = TaxLedgerPicks::default();
    if let Some(stored) = &v.gst {
        for l in &stored.lines {
            let pool = candidate_pool(&ledgers, l.kind, l.rate_percent.0);
            if pool.len() > 1 && pool.contains(&l.ledger) {
                picks = picks.with(l.kind, Some(l.rate_percent.0), Some(l.ledger));
            }
        }
        return picks;
    }
    for line in &v.ledger_lines {
        let Some(tax) = masters
            .ledgers
            .get(&line.ledger)
            .and_then(|l| l.tax)
            .filter(|t| is_gst_head(t.kind))
        else {
            continue;
        };
        let rivals = ledgers
            .iter()
            .filter(|l| l.kind == tax.kind && l.id != line.ledger)
            .count();
        if rivals == 0 {
            continue;
        }
        let percent = tax.rate_percent.map(|rate| rate.0);
        picks = picks.with(tax.kind, percent, Some(line.ledger));
    }
    picks
}
