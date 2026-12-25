//! The quarter's sums on which no tax was deducted or collected (round s110).
//!
//! The statement is built from the duty lines, so a sum with no tax has no row. The rules ask for
//! particulars of some of them: the amount paid "on which tax was not deducted in view of the
//! issue of certificate of no deduction of tax under section 197" (Income-tax Rules 1962 r.31A(4)),
//! and the amount received "on which tax was not collected in view of the furnishing of declaration
//! under sub-section (1A) of section 206C" (r.31AA(4); both read 2026-12-20 on
//! `wm.incometaxindia.gov.in`). The file formats give such a row a flag (A for a certificate) and,
//! a nil challan to stand under; [`super::statement`] writes them: in Forms 26Q and 140 for a
//! certificate (A) and a transporter's declaration (T; r.31A(4) asks for the sums under s.194C(6)
//! too), in Forms 27EQ and 143 for a certificate (A) and a buyer's declaration (B). A sum within
//! the limit has a flag as well (Y), which is written when the person asks for it: the rules do
//! not, and Protean's Deductors' Manual says it "may be selected".

use std::collections::BTreeSet;

use ledgerly_core::{Date, FinancialYear, LedgerId, Outcome, Paise, VoucherId};
use ledgerly_model::{Books, Voucher};
use ledgerly_tds::pack::{PayerRule, TaxBase};
use ledgerly_tds::{
    DeducteeType, DeductionStatus, RateBasis, TcsNature, TcsStatus, TdsNature, TdsWorking,
    collect::TcsWorking, tds_rule,
};
use serde::Serialize;

use super::TaxKind;
use super::payment::DutyMap;
use super::voucher::{counts, readable_workings, stored_tcs_working, voucher_ref};
use crate::error::ApiError;

/// Why no tax was deducted or collected on a sum.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UntaxedReason {
    /// A certificate for no deduction or collection; the statement must give its particulars.
    NilCertificate(String),
    /// A transporter's declaration with its PAN (1961 s.194C(6)); the statement must give its
    /// particulars.
    Transporter,
    /// The buyer's declaration that the goods are for manufacture (1961 s.206C(1A)); the
    /// statement must give its particulars.
    ManufacturingDeclaration,
    /// The sums had not passed the limit, and no later voucher took them past it.
    WithinLimit,
    /// The sums had not passed the limit when it was saved, but they did on the voucher named
    /// (entered before it, though dated after it), which did not deduct on it.
    LimitPassedOn(String),
}

/// One sum of the quarter with no tax on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UntaxedSum {
    /// The voucher.
    pub voucher: VoucherId,
    /// Its number, else its id.
    pub number: String,
    /// Its date.
    pub date: Date,
    /// The party's ledger, if the voucher names one.
    pub party: Option<LedgerId>,
    /// The deductee or buyer kind the working used.
    pub party_type: DeducteeType,
    /// The nature of payment; `None` for goods collected on (TCS).
    pub nature: Option<TdsNature>,
    /// The nature of goods; `None` for a payment (TDS).
    pub goods: Option<TcsNature>,
    /// The deductee's or buyer's name.
    pub party_name: String,
    /// The provision.
    pub section: String,
    /// The sum.
    pub amount: Paise,
    /// Why it has no tax.
    pub reason: UntaxedReason,
}

impl UntaxedSum {
    /// Whether the rules ask for this sum's particulars in the statement, so that a file without
    /// it is incomplete.
    #[must_use]
    pub fn needed_in_statement(&self) -> bool {
        match self.reason {
            UntaxedReason::NilCertificate(_)
            | UntaxedReason::Transporter
            | UntaxedReason::ManufacturingDeclaration => true,
            UntaxedReason::WithinLimit | UntaxedReason::LimitPassedOn(_) => false,
        }
    }

    /// The sum and its reason in words, naming the voucher.
    #[must_use]
    pub fn text(&self) -> String {
        let why = match &self.reason {
            UntaxedReason::NilCertificate(n) => {
                format!("certificate {n} allows no deduction or collection")
            }
            UntaxedReason::Transporter => {
                "the contractor's transporter's declaration is held".to_owned()
            }
            UntaxedReason::ManufacturingDeclaration => {
                "the buyer declared the goods are for manufacture".to_owned()
            }
            UntaxedReason::WithinLimit => "the sums are within the limit".to_owned(),
            UntaxedReason::LimitPassedOn(later) => format!(
                "the sums passed the limit on voucher {later}, which was saved before this one \
                 and did not deduct on it; the next voucher to the party deducts it, or cancel \
                 {later} and enter it again"
            ),
        };
        format!(
            "Voucher {} of {}, {}, {}, {}: no tax, {why}.",
            self.number,
            self.date,
            self.party_name,
            self.section,
            self.amount.to_rupees()
        )
    }
}

fn number_of(v: &Voucher) -> String {
    v.number
        .as_deref()
        .map_or_else(|| v.id.0.to_string(), str::to_owned)
}

fn party_of(map: &DutyMap, v: &Voucher) -> Option<LedgerId> {
    v.ledger_lines
        .iter()
        .find(|l| map.party.contains(&l.ledger))
        .map(|l| l.ledger)
}

/// What the vouchers say of each other's sums, by voucher.
struct Linked {
    /// The sums a later voucher caught up, with their nature.
    caught: BTreeSet<(String, TdsNature)>,
    /// The advances a bill is set against: part of that bill's sum, listed or taxed there.
    billed: BTreeSet<String>,
    /// The vouchers paid with no tax under a transporter's declaration.
    exempt: BTreeSet<String>,
}

fn linked(books: &Books) -> Linked {
    let caught: BTreeSet<(String, TdsNature)> = books
        .vouchers
        .values()
        .filter(|v| counts(v))
        .flat_map(|v| {
            readable_workings(v)
                .into_iter()
                .flat_map(|w| w.catch_up.into_iter().map(move |c| (c.id, w.nature)))
        })
        .collect();
    let billed: BTreeSet<String> = books
        .vouchers
        .values()
        .filter(|v| counts(v))
        .flat_map(readable_workings)
        .flat_map(|w| w.advance_cover.into_iter().map(|c| c.voucher))
        .collect();
    let exempt: BTreeSet<String> = books
        .vouchers
        .values()
        .filter(|v| counts(v))
        .filter(|v| {
            readable_workings(v)
                .iter()
                .any(|w| w.status == DeductionStatus::Transporter)
        })
        .map(|v| voucher_ref(v.id))
        .collect();
    Linked {
        caught,
        billed,
        exempt,
    }
}

/// The untaxed sums dated in `from..=to`, in date order. `abroad` picks the sums to parties
/// outside India, as the return does; these have no limit, so only a resident's are listed.
#[allow(
    clippy::too_many_lines,
    reason = "one row's fields, then each tax's sums in turn"
)]
pub(super) fn untaxed_sums(
    books: &Books,
    map: &DutyMap,
    tax: TaxKind,
    (from, to): (Date, Date),
    abroad: bool,
) -> Result<Vec<UntaxedSum>, ApiError> {
    if abroad {
        return Ok(Vec::new());
    }
    let Linked {
        caught,
        billed,
        exempt,
    } = linked(books);
    let mut out = Vec::new();
    let mut quarter: Vec<&Voucher> = books
        .vouchers
        .values()
        .filter(|v| counts(v) && v.date >= from && v.date <= to)
        .collect();
    quarter.sort_by_key(|v| (v.date, v.id));
    for v in quarter {
        let party = party_of(map, v);
        let row = |section: String, amount: Paise, reason: UntaxedReason, kind, (nature, goods)| {
            UntaxedSum {
                voucher: v.id,
                number: number_of(v),
                date: v.date,
                party,
                party_type: kind,
                nature,
                goods,
                party_name: party
                    .and_then(|p| books.masters.ledgers.get(&p))
                    .map_or_else(String::new, |l| l.name.clone()),
                section,
                amount,
                reason,
            }
        };
        match tax {
            TaxKind::Tds => {
                for w in readable_workings(v) {
                    let own = voucher_ref(v.id);
                    if caught.contains(&(own.clone(), w.nature)) {
                        continue;
                    }
                    let Some(reason) = tds_reason(books, map, v, party, &w)? else {
                        continue;
                    };
                    let amount = match reason {
                        // Its advance is a row of its own, on the date it was paid.
                        UntaxedReason::Transporter => less_advances(&w, &exempt)?,
                        // The base is already without what such an advance paid.
                        UntaxedReason::NilCertificate(_) => w.base,
                        UntaxedReason::WithinLimit
                        | UntaxedReason::LimitPassedOn(_)
                        | UntaxedReason::ManufacturingDeclaration => {
                            if billed.contains(&own) {
                                continue;
                            }
                            w.base
                        }
                    };
                    if !amount.is_zero() {
                        out.push(row(
                            w.section,
                            amount,
                            reason,
                            w.deductee,
                            (Some(w.nature), None),
                        ));
                    }
                }
            }
            TaxKind::Tcs => {
                if let Some(Ok(w)) = stored_tcs_working(v)
                    && let Some(reason) = tcs_reason(&w)
                {
                    out.push(row(
                        w.section,
                        w.base,
                        reason,
                        w.buyer,
                        (None, Some(w.nature)),
                    ));
                }
            }
        }
    }
    Ok(out)
}

/// The sum of `w` without the parts paid by advances that are exempt sums of their own.
fn less_advances(w: &TdsWorking, exempt: &BTreeSet<String>) -> Result<Paise, ApiError> {
    w.advance_cover
        .iter()
        .filter(|c| exempt.contains(&c.voucher))
        .try_fold(w.base, |left, c| left.checked_sub(c.amount))
        .map_err(|e| ledgerly_tds::TdsError::from(e).into())
}

fn tcs_reason(w: &TcsWorking) -> Option<UntaxedReason> {
    match w.status {
        TcsStatus::Collected => nil_certificate(w.rate_basis, w.tax, w.certificate.as_ref()),
        TcsStatus::ManufacturingDeclaration => Some(UntaxedReason::ManufacturingDeclaration),
        TcsStatus::BelowThreshold => Some(UntaxedReason::WithinLimit),
        TcsStatus::BuyerDeductedTds => None,
    }
}

fn nil_certificate(
    basis: RateBasis,
    tax: Paise,
    certificate: Option<&String>,
) -> Option<UntaxedReason> {
    match basis {
        RateBasis::LowerCertificate if tax.is_zero() => Some(UntaxedReason::NilCertificate(
            certificate.cloned().unwrap_or_default(),
        )),
        RateBasis::LowerCertificate
        | RateBasis::Normal
        | RateBasis::NoPan
        | RateBasis::NonFiler => None,
    }
}

fn tds_reason(
    books: &Books,
    map: &DutyMap,
    v: &Voucher,
    party: Option<LedgerId>,
    w: &TdsWorking,
) -> Result<Option<UntaxedReason>, ApiError> {
    Ok(match w.status {
        DeductionStatus::Deducted => {
            nil_certificate(w.rate_basis, w.total_tax, w.certificate.as_ref())
        }
        DeductionStatus::NotRequired => None,
        DeductionStatus::Transporter => Some(UntaxedReason::Transporter),
        DeductionStatus::BelowThreshold => Some(
            passed_later(books, map, v, party, w)?
                .map_or(UntaxedReason::WithinLimit, UntaxedReason::LimitPassedOn),
        ),
    })
}

/// The first voucher of the year, dated on or after `v`, that deducted on `w`'s nature for the
/// same party with the sums past the yearly (or, for rent, monthly) limit, but without `v`'s sum:
/// `v` was saved after it. Only for the natures whose whole sums are taxed past one limit every
/// payer shares; a contractor's bill taxed for its own size passes no yearly limit.
fn passed_later(
    books: &Books,
    map: &DutyMap,
    v: &Voucher,
    party: Option<LedgerId>,
    w: &TdsWorking,
) -> Result<Option<String>, ApiError> {
    let Outcome::Value(rule) = tds_rule(w.nature, v.date) else {
        return Ok(None);
    };
    let limit = match (rule.payer, rule.base, rule.aggregate_limit) {
        (PayerRule::SpecifiedPerson, TaxBase::WholeSum, Some(limit)) => limit,
        (
            PayerRule::SpecifiedPerson
            | PayerRule::Buyer
            | PayerRule::Interest(_)
            | PayerRule::AnyPerson { .. },
            _,
            _,
        ) => return Ok(None),
    };
    if party.is_none() {
        return Ok(None);
    }
    let year = FinancialYear::containing(v.date)
        .and_then(FinancialYear::period)
        .map_err(ledgerly_tds::TdsError::from)?;
    let monthly = w.nature.limited_by_month();
    let same_month = |d: Date| d.year() == v.date.year() && d.month() == v.date.month();
    let mut later: Vec<&Voucher> = books
        .vouchers
        .values()
        .filter(|x| {
            counts(x)
                && x.id != v.id
                && x.date >= v.date
                && year.contains(x.date)
                && (!monthly || same_month(x.date))
                && party_of(map, x) == party
        })
        .collect();
    later.sort_by_key(|x| (x.date, x.id));
    Ok(later
        .into_iter()
        .find(|x| {
            readable_workings(x).iter().any(|y| {
                y.nature == w.nature
                    && y.status == DeductionStatus::Deducted
                    && y.year_total > limit
            })
        })
        .map(number_of))
}
