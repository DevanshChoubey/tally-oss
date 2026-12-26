//! GSTR-3B table 6.1, payment of tax: the output tax of a period set off against the input tax
//! credit the user accepted in IMS, giving the tax payable in cash per head (round s16, engine
//! item E-1).
//!
//! # What is worked out
//!
//! * The liability is the outward tax of tables 3.1(a) and 3.1(b) of [`Api::gstr3b`], by head
//!   ([`Gstr3bWorking::outward_tax_payable`]).
//! * The credit is the tax of the documents of the period's 2B file whose IMS action the user
//!   recorded as Accept. A document with no action is shown apart as "deemed accepted when 2B is
//!   generated" and is **not** used; a rejected or pending document is neither. That is a product
//!   policy: what the user claims in table 4 is the user's choice, and this shows the cash needed
//!   when only the credit accepted by the user is claimed. Sources for the portal's treatment of
//!   no action, pending and rejected records (read 2026-11-26; the GSTN FAQs themselves could not
//!   be read, so this is `pending observed`): Zoho Books Academy, "FAQs about the IMS in the GST
//!   portal" (zoho.com/in/books/academy/taxes-and-compliance/ims-in-gst.html), which says a record
//!   with no action is accepted and flows into GSTR-2B, a pending record appears in neither
//!   GSTR-2B nor GSTR-3B, and a rejected record falls in the rejected section.
//! * Reverse charge (round s66): the tax of table 3.1(d) is not output tax (CGST Act s.2(82)), so
//!   the credit ledger never pays it (s.49(4)); it is paid in cash, shown as its own row with each
//!   head rounded to the rupee (s.170), and never passed to the set-off. The credit of table
//!   4(A)(3) joins the accepted credit: reverse-charge records are not part of IMS (GSTN, "FAQs on
//!   IMS Dashboard", FAQ 8 and 17, <https://tutorial.gst.gov.in/userguide/returns/FAQ_IMS_Dashboard.htm>,
//!   read 2026-12-09), so the books' 4(A)(3) is the credit claimed for them, on the footing of
//!   [`ledgerly_gst::gstr3b`] (Rule 36(1)(b), the tax paid with the same return). For the same
//!   reason a 2B document marked reverse charge (`rev` "Y") is neither accepted nor "no action"
//!   credit here; an accepted document whose file does not say (`rev` absent) refuses the
//!   payment, and one with no action is shown apart as any other (it is never used).
//! * Rule 37 (round s73): credit the same return reverses in table 4(B)(2) cannot pay its tax, so
//!   the credit (accepted, reverse-charge and the opening balance) is reduced by the 4(B)(2)
//!   reversal of the working, head by head, before the set-off and Rule 86B
//!   ([`ledgerly_gst::setoff::credit_after_reversal`]). A reversal larger than the credit of a
//!   head makes the payment `Unsupported`. When 4(B)(2) is not worked out (no filing frequency,
//!   or a bill that cannot be told) the credit is used as before, before any such reversal, and
//!   the working's table 4 says 4(B)(2) is not given.
//! * The set-off is [`ledgerly_gst::setoff::set_off`] (CGST Act s.49(5), s.49A, Rule 88A, s.170).
//!
//! # What is `Unsupported`
//!
//! * Round s93: credit reclaimed by journals dated in the month adds to the credit, and credit
//!   reversed by journals comes off with the Rule 37 reversal. A journal adjustment the working
//!   cannot read (an unreadable mark, a reclaim above its balance, a reversal above the credit)
//!   leaves the payment `Unsupported` with the same reason. The closing balance still leaves out
//!   refunds, DRC-03 payments and other movements of the credit ledger.
//! * No 2B file for the period: the credit the user accepted cannot be known.
//! * A period before s.49A, and a period whose table 3.1(d) or 4(A)(3) is `Unsupported` (with
//!   that table's reason).
//! * Taxable supplies of the month above ₹50 lakh when Rule 86B would change the result and an
//!   exception the caller has not answered could change it ([`PaymentInputs::rule_86b`]; the
//!   rule and its reading are in [`ledgerly_gst::setoff`]), and a period longer than a month
//!   above that limit.
//! * An accepted document that is a credit or debit note, is marked "ITC not available" in the
//!   file, has no tax split, does not agree with the books (not a matched row), or carries more
//!   credit than the books show as eligible: the credit would be a guess.
//!
//! # The electronic credit ledger's balance
//!
//! [`Api::gstr3b_payment_with`] takes the balance the portal shows per tax head at the start of
//! the month ([`PaymentInputs::opening_credit`]), sets it off with the month's credit, and
//! reports the closing balance. With none given the working sets only
//! this period's accepted credit off against this period's tax, as before, and reports no
//! closing balance. [`Api::gstr3b_payment`] gives the answers stored for the registration and
//! month ([`Api::gstr3b_payment_answers`], module `gstr3b_answers`); the electronic cash ledger
//! is not read.

use ledgerly_core::{Gstin, Outcome, Paise, Period};
use ledgerly_gst::recon2b::{ImsAction, ReconState};
use ledgerly_gst::setoff::{
    PaymentInputs, Rule86bStatus, SetOff, credit_after_reversal, credit_with_opening,
    round_to_rupee, section_49a_in_force, set_off_rule_86b,
};
use ledgerly_gst_formats::gstr2b::{
    InwardDoc, InwardDocKind, ItcAvailability, TaxAmounts, parse_gstr2b,
};
use ledgerly_gst_formats::gstr3b::Gstr3bTaxAmounts;

use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::Gstr3bWorking;
use crate::recon::{last_import, same_gstin};

/// GSTR-3B table 6.1 for one period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gstr3bPayment {
    /// The working the liability and the books' credit come from.
    pub working: Gstr3bWorking,
    /// Output tax of the period, tables 3.1(a) and 3.1(b), by head.
    pub liability: Gstr3bTaxAmounts,
    /// Credit the books could claim, table 4(A)(5), by head.
    pub credit_in_books: Gstr3bTaxAmounts,
    /// Credit of the 2B documents the user accepted in IMS, by head. It is used, with
    /// [`Gstr3bPayment::credit_reverse_charge`].
    pub credit_accepted: Gstr3bTaxAmounts,
    /// Credit of the 2B documents with no IMS action, by head: deemed accepted when 2B is
    /// generated. A supplier's credit note counts against it. Shown apart; not used.
    pub credit_no_action: Gstr3bTaxAmounts,
    /// How many 2B documents have no IMS action.
    pub no_action_documents: usize,
    /// Credit of table 4(A)(3), by head: reverse-charge credit, which is not part of IMS. Used
    /// with [`Gstr3bPayment::credit_accepted`].
    pub credit_reverse_charge: Gstr3bTaxAmounts,
    /// The set-off of [`Gstr3bPayment::credit_accepted`] and
    /// [`Gstr3bPayment::credit_reverse_charge`] against [`Gstr3bPayment::liability`].
    pub set_off: SetOff,
    /// Tax of table 3.1(d), payable in cash only (CGST Act s.49(4) with s.2(82)), each head
    /// rounded to the rupee (s.170).
    pub reverse_charge_cash: Gstr3bTaxAmounts,
    /// The electronic credit ledger's balance at the start of the month, as the caller gave it
    /// (`None`: not given, and the set-off used none).
    pub opening_credit: Option<Gstr3bTaxAmounts>,
    /// The ledger's balance at the end of the month's set-off, by head: the credit not used.
    /// `None` when no opening balance was given, since the closing balance is not known then.
    /// It covers this set-off only: refunds, DRC-03 payments, reversals and other movements of
    /// the credit ledger are not in it, so it need not equal what the portal shows afterwards.
    pub credit_closing: Option<Gstr3bTaxAmounts>,
    /// How Rule 86B (one per cent of the output tax in cash) stood for the period. When this is
    /// [`Rule86bStatus::Capped`], how the one per cent cash is split between the tax heads in
    /// [`Gstr3bPayment::set_off`] is a suggestion (the taxpayer chooses the split, and this takes
    /// it first on integrated, then central, then State/UT tax); only the total is the rule's.
    pub rule_86b: Rule86bStatus,
}

impl Gstr3bPayment {
    /// Everything payable in cash: the set-off's cash and the reverse-charge tax, the heads
    /// added. Each cell (a head's other-than-reverse-charge or reverse-charge figure) is rounded
    /// on its own (s.170), as the portal shows them as separate cells; this is the sum of the
    /// rounded cells, not a challan amount.
    ///
    /// # Errors
    /// [`ApiError`] on overflow.
    pub fn cash_total(&self) -> Result<Paise, ApiError> {
        let r = self.reverse_charge_cash;
        let sum = |x: Paise, y: Paise| {
            x.checked_add(y)
                .map_err(|e| ApiError::from(ledgerly_gst::GstError::from(e)))
        };
        sum(
            sum(
                sum(sum(self.set_off.cash_total()?, r.integrated)?, r.central)?,
                r.state_ut,
            )?,
            r.cess,
        )
    }
}

fn add_heads(a: Gstr3bTaxAmounts, t: TaxAmounts) -> Result<Gstr3bTaxAmounts, ApiError> {
    let sum = |x: Paise, y: Paise| {
        x.checked_add(y)
            .map_err(|e| ApiError::from(ledgerly_gst::GstError::from(e)))
    };
    Ok(Gstr3bTaxAmounts {
        integrated: sum(a.integrated, t.igst)?,
        central: sum(a.central, t.cgst)?,
        state_ut: sum(a.state_ut, t.sgst)?,
        cess: sum(a.cess, t.cess)?,
    })
}

/// The credit of a 2B document: a supplier's credit note takes credit away.
fn signed(kind: InwardDocKind, t: TaxAmounts) -> Result<TaxAmounts, ApiError> {
    let less = |x: Paise| {
        Paise::ZERO
            .checked_sub(x)
            .map_err(|e| ApiError::from(ledgerly_gst::GstError::from(e)))
    };
    match kind {
        InwardDocKind::Invoice | InwardDocKind::DebitNote => Ok(t),
        InwardDocKind::CreditNote => Ok(TaxAmounts {
            taxable: less(t.taxable)?,
            igst: less(t.igst)?,
            cgst: less(t.cgst)?,
            sgst: less(t.sgst)?,
            cess: less(t.cess)?,
        }),
    }
}

fn add_amounts(a: Gstr3bTaxAmounts, b: Gstr3bTaxAmounts) -> Result<Gstr3bTaxAmounts, ApiError> {
    add_heads(
        a,
        TaxAmounts {
            taxable: Paise::ZERO,
            igst: b.integrated,
            cgst: b.central,
            sgst: b.state_ut,
            cess: b.cess,
        },
    )
}

/// The credit that can pay tax: the credit of the period and the ledger's opening balance, less the
/// Rule 37(1) reversal of table 4(B)(2) in the same return (CBIC Circular 170/02/2022-GST para
/// 4.3 C). When 4(B)(2) is not worked out (no filing frequency, or a bill that cannot be told),
/// the credit is before any such reversal and the screen says so.
fn credit_for_set_off(
    working: &Gstr3bWorking,
    credit: Gstr3bTaxAmounts,
    opening: Option<Gstr3bTaxAmounts>,
) -> Result<Outcome<Gstr3bTaxAmounts>, ApiError> {
    let credit = credit_with_opening(credit, opening)?;
    let table = match &working.itc_table_4 {
        Outcome::Value(table) => table,
        // A journal adjustment that cannot be read, or a reclaim above its balance, must not be
        // paid as if the journal did not exist (round s93).
        Outcome::Unsupported(u) if u.what == ledgerly_gst::itc_adjustment::ADJUSTMENT_WHAT => {
            return Ok(Outcome::Unsupported(u.clone()));
        }
        Outcome::Unsupported(_) => return Ok(Outcome::Value(credit)),
    };
    // Credit reclaimed by journals in the return adds to the credit; journal reversals and the
    // Rule 37 reversal (when it is worked out) take it off (round s93).
    let credit = add_amounts(credit, table.reclaimed)?;
    let rule_37 = match &table.reversed_rule_37 {
        Outcome::Value(r) => Some(*r),
        Outcome::Unsupported(_) => None,
    };
    let off = add_amounts(table.reversed_other, rule_37.unwrap_or_default())?;
    if rule_37.is_none() && off == Gstr3bTaxAmounts::default() {
        return Ok(Outcome::Value(credit));
    }
    Ok(credit_after_reversal(credit, off)?)
}

fn exceeds(accepted: Gstr3bTaxAmounts, books: Gstr3bTaxAmounts) -> bool {
    accepted.integrated > books.integrated
        || accepted.central > books.central
        || accepted.state_ut > books.state_ut
        || accepted.cess > books.cess
}

fn unsupported<T>(what: &str, reason: String) -> Outcome<T> {
    Outcome::unsupported(what, reason)
}

/// The credit the user accepted in IMS and the credit with no action yet, from the period's 2B
/// file, with the number of documents that have no action.
fn tally_ims(
    rows: &[crate::recon::Gstr2bRow],
    data: &ledgerly_gst_formats::gstr2b::Gstr2b,
) -> Result<Outcome<(Gstr3bTaxAmounts, Gstr3bTaxAmounts, usize)>, ApiError> {
    let docs: Vec<(&str, &InwardDoc)> = ledgerly_gst::recon2b::portal_documents(data);
    let mut accepted = Gstr3bTaxAmounts::default();
    let mut no_action = Gstr3bTaxAmounts::default();
    let mut no_action_documents = 0_usize;
    // A supplier can give an invoice and a note the same number (each has its own series), so each
    // document is taken once; found by number alone, the first would be counted for both.
    let mut taken = std::collections::BTreeSet::new();
    for row in rows {
        let found = docs.iter().enumerate().find(|(at, (ctin, d))| {
            !taken.contains(at)
                && same_gstin(ctin, &row.supplier_gstin)
                && d.number == row.doc_number
                && d.reverse_charge == row.reverse_charge
        });
        let Some((at, (_, doc))) = found else {
            continue;
        };
        taken.insert(at);
        // Reverse-charge records are not part of IMS (GSTN IMS FAQ 8 and 17); their credit is
        // the books' 4(A)(3). An action on one is refused when recorded, but a company file
        // written before that refusal can still hold one, so it is skipped here too.
        // A document whose file does not say: credit from it is not used (an accepted one
        // refuses the payment); with no action it is shown apart as before, as it is never used.
        // The no-action count below is the one `Gstr2bRow::awaits_ims_action` gives Home.
        match (row.reverse_charge, row.action) {
            (Some(true), _) => continue,
            (None, Some(ImsAction::Accept)) => {
                return Ok(unsupported(
                    "GSTR-3B payment of tax",
                    format!(
                        "accepted 2B document {} does not say whether it is under reverse charge, so whether it is part of IMS is not known",
                        doc.number
                    ),
                ));
            }
            (Some(false) | None, _) => {}
        }
        match row.action {
            Some(ImsAction::Accept) => {
                if let Some(reason) = refusal(doc, row.state) {
                    return Ok(unsupported("GSTR-3B payment of tax", reason));
                }
                let totals = match doc.tax_totals().map_err(ledgerly_gst::GstError::from)? {
                    Outcome::Value(t) => t,
                    Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
                };
                accepted = add_heads(accepted, totals)?;
            }
            None => {
                let totals = match doc.tax_totals().map_err(ledgerly_gst::GstError::from)? {
                    Outcome::Value(t) => t,
                    Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
                };
                no_action = add_heads(no_action, signed(doc.kind, totals)?)?;
                no_action_documents += 1;
            }
            Some(ImsAction::Reject | ImsAction::Pending) => {}
        }
    }
    Ok(Outcome::Value((accepted, no_action, no_action_documents)))
}

/// Why an accepted document cannot be counted as credit, `None` when it can.
fn refusal(doc: &InwardDoc, state: ReconState) -> Option<String> {
    let name = &doc.number;
    match doc.kind {
        InwardDocKind::Invoice => {}
        InwardDocKind::CreditNote | InwardDocKind::DebitNote => {
            return Some(format!(
                "accepted note {name} is a credit or debit note; how it nets against credit is not worked out"
            ));
        }
    }
    match &doc.itc_available {
        Some(ItcAvailability::Available) => {}
        Some(ItcAvailability::Unavailable | ItcAvailability::Other(_)) | None => {
            return Some(format!(
                "accepted document {name} is not marked as carrying input tax credit in the 2B file"
            ));
        }
    }
    match state {
        ReconState::Matched => None,
        ReconState::ValueDiffers
        | ReconState::DateDiffers
        | ReconState::NotInBooks
        | ReconState::PossibleDuplicate
        | ReconState::NotComparable => Some(format!(
            "accepted document {name} does not agree with a purchase in the books, so its credit is not certain"
        )),
    }
}

/// The calendar month holding `day`.
pub(crate) fn month_of(day: ledgerly_core::Date) -> Option<Period> {
    let from = day.replace_day(1).ok()?;
    let last = time::util::days_in_month(from.month(), from.year());
    let to = from.replace_day(last).ok()?;
    Period::new(from, to).ok()
}

/// What Home shows of GST for one month: the cash payable and the IMS count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeGst {
    /// The tax payable in cash for the month (GSTR-3B 6.1: after the credit accepted in IMS and the
    /// reverse-charge credit, with the reverse-charge tax in cash): [`Gstr3bPayment::cash_total`],
    /// the sum of the rounded cells, not a challan amount.
    pub cash_payable: Outcome<Paise>,
    /// How many 2B records have no IMS action; `None` when there is no 2B file or the return
    /// was marked filed.
    pub ims_no_action: Outcome<Option<usize>>,
}

/// Why the payment of tax of `period` is not worked out from `working` at all.
fn no_set_off(working: &Gstr3bWorking, period: Period) -> Option<&'static str> {
    if !section_49a_in_force(period.from()) {
        return Some("the set-off order of CGST Act s.49A applies from February 2019 only");
    }
    // The portal puts a liability below zero in the Negative Liability Statement and uses it in a
    // later period (<https://tutorial.gst.gov.in/userguide/ledgers/Manual_negativeliabilitystatement.htm>,
    // read 2026-12-25); the books do not hold that statement.
    working.outward_below_zero().then_some(
        "the credit notes or the adjusted advances of the period take a figure of table 3.1 below zero; the portal keeps such a liability in its Negative Liability Statement and sets it off itself, so set the tax off there",
    )
}

impl Api {
    /// What Home shows of GST for the calendar month of `as_of`, for the company's one regular
    /// registration. A company with none, or more than one, gets `Unsupported` cash and no
    /// count: Home does not pick a registration. A user whose level may not display the GST
    /// reports gets neither, and each says so.
    ///
    /// # Errors
    /// As [`Api::gstr3b_payment`].
    pub fn home_gst(&self, as_of: ledgerly_core::Date) -> Result<HomeGst, ApiError> {
        match self.guard_report(
            crate::security::ReportFacility::GstReports,
            crate::security::Action::Display,
        ) {
            Ok(()) => {}
            Err(ApiError::AccessDenied(why)) => {
                return Ok(HomeGst {
                    cash_payable: crate::home::not_shown("GST cash payable", &why),
                    ims_no_action: crate::home::not_shown("IMS", &why),
                });
            }
            Err(e) => return Err(e),
        }
        let Outcome::Value(books) = self.cached_books()? else {
            return Ok(HomeGst {
                cash_payable: Outcome::unsupported("Needs GSTR-2B", "the books could not be read"),
                ims_no_action: Outcome::Value(None),
            });
        };
        let Some(period) = month_of(as_of) else {
            return Ok(HomeGst {
                cash_payable: Outcome::unsupported("GST cash payable", "the month is not a date"),
                ims_no_action: Outcome::Value(None),
            });
        };
        let Some(gstin) = crate::nudges::single_regular_gstin(books, period) else {
            return Ok(HomeGst {
                cash_payable: Outcome::unsupported(
                    "GST cash payable",
                    "the company needs one regular GST registration",
                ),
                ims_no_action: Outcome::Value(None),
            });
        };
        let cash_payable = match self.gstr3b_payment(&gstin, period)? {
            Outcome::Value(p) => match p.cash_total() {
                Ok(total) => Outcome::Value(total),
                Err(e) => Outcome::unsupported("GST cash payable", e.to_string()),
            },
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
        };
        Ok(HomeGst {
            cash_payable,
            ims_no_action: self.ims_no_action_count(&gstin, period)?,
        })
    }

    /// GSTR-3B table 6.1 for `gstin` and `period`: the tax payable in cash after the credit the
    /// user accepted in IMS is set off (see the module docs for what is counted and refused).
    /// It uses the answers stored for the registration and month ([`Api::gstr3b_payment_answers`]);
    /// with none stored it is [`Api::gstr3b_payment_with`] with `PaymentInputs::default()`.
    ///
    /// # Errors
    /// As [`Api::gstr3b`] and [`Api::gstr2b_reconciliation`], and [`ApiError::BadSetting`] when a
    /// stored answer cannot be read.
    pub fn gstr3b_payment(
        &self,
        gstin: &Gstin,
        period: Period,
    ) -> Result<Outcome<Gstr3bPayment>, ApiError> {
        let inputs = self.gstr3b_payment_inputs(gstin, period)?;
        self.gstr3b_payment_with(gstin, period, &inputs)
    }

    /// [`Api::gstr3b_payment`] with what the caller answers instead of what is stored: the credit
    /// ledger's opening balance and the exceptions of Rule 86B (see the module docs). Stored
    /// answers are not read.
    ///
    /// # Errors
    /// As [`Api::gstr3b_payment`], and when an amount of `inputs` is negative.
    pub fn gstr3b_payment_with(
        &self,
        gstin: &Gstin,
        period: Period,
        inputs: &PaymentInputs,
    ) -> Result<Outcome<Gstr3bPayment>, ApiError> {
        let working = match self.gstr3b(gstin, period)? {
            Outcome::Value(w) => w,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Some(why) = no_set_off(&working, period) {
            return Ok(unsupported("GSTR-3B payment of tax", why.to_owned()));
        }
        let reverse_charge_tax = match &working.inward_reverse_charge {
            Outcome::Value(t) => t.tax,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u.clone())),
        };
        let credit_reverse_charge = match &working.itc_reverse_charge {
            Outcome::Value(t) => t.itc,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u.clone())),
        };
        let records = self.journal()?;
        let Some((_, json)) = last_import(&records, gstin, period) else {
            return Ok(unsupported(
                "Needs GSTR-2B",
                "no GSTR-2B file is imported for the period, so the credit accepted in IMS is not known".to_owned(),
            ));
        };
        let rec = match self.gstr2b_reconciliation(gstin, period)? {
            Outcome::Value(r) => r,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let data = parse_gstr2b(json)?;
        let (accepted, no_action, no_action_documents) = match tally_ims(&rec.rows, &data)? {
            Outcome::Value(t) => t,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if exceeds(accepted, working.itc_all_other) {
            return Ok(unsupported(
                "GSTR-3B payment of tax",
                "the credit accepted in IMS is more than the credit the books show as eligible, so some of it is blocked or ineligible, or a debit note to a supplier has returned part of it".to_owned(),
            ));
        }
        let liability = working.outward_tax_payable()?;
        let credit = match credit_for_set_off(
            &working,
            add_amounts(accepted, credit_reverse_charge)?,
            inputs.opening_credit,
        )? {
            Outcome::Value(c) => c,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let (rule_86b, result) = match set_off_rule_86b(
            period,
            working.outward_taxable_value,
            liability,
            credit,
            &inputs.rule_86b,
        )? {
            Outcome::Value(r) => (r.status, r.set_off),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let credit_closing = inputs.opening_credit.map(|_| result.credit_unused);
        let reverse_charge_cash = Gstr3bTaxAmounts {
            integrated: round_to_rupee(reverse_charge_tax.integrated)?,
            central: round_to_rupee(reverse_charge_tax.central)?,
            state_ut: round_to_rupee(reverse_charge_tax.state_ut)?,
            cess: round_to_rupee(reverse_charge_tax.cess)?,
        };
        Ok(Outcome::Value(Gstr3bPayment {
            credit_in_books: working.itc_all_other,
            liability,
            credit_accepted: accepted,
            credit_no_action: no_action,
            no_action_documents,
            credit_reverse_charge,
            set_off: result,
            reverse_charge_cash,
            opening_credit: inputs.opening_credit,
            credit_closing,
            rule_86b,
            working,
        }))
    }

    /// How many documents of the period's 2B file that are part of IMS have no IMS action (a
    /// document marked reverse charge is not, GSTN IMS FAQ 8 and 17), `None` when there is no
    /// file or GSTR-3B for the period was marked filed (then the actions are final).
    ///
    /// # Errors
    /// As [`Api::gstr2b_reconciliation`].
    pub fn ims_no_action_count(
        &self,
        gstin: &Gstin,
        period: Period,
    ) -> Result<Outcome<Option<usize>>, ApiError> {
        let rec = match self.gstr2b_reconciliation(gstin, period)? {
            Outcome::Value(r) => r,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if rec.file_name.is_none() || rec.filed_on.is_some() {
            return Ok(Outcome::Value(None));
        }
        let count = rec.rows.iter().filter(|r| r.awaits_ims_action()).count();
        Ok(Outcome::Value(Some(count)))
    }
}
