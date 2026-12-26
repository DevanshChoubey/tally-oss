//! TDS on one voucher: the threshold test, the rate, and the tax.
//!
//! The law taxes "the entire amount" once the threshold is crossed (2025 Act s.393(1)(a); the
//! provisos to 1961 ss.194C(5), 194H and 194J(1)). So when a bill takes the year's sums past the
//! threshold, tax is deducted on this bill and on the year's earlier bills on which nothing was
//! deducted; those earlier bills appear as their own catch-up lines.

use ledgerly_core::{
    Date, Decimal, FinancialYear, LedgerId, Outcome, Paise, Rate, RoundingRule,
    money_ops::percent_of,
};
use serde::{Deserialize, Serialize};

use crate::error::TdsError;
use crate::nature::{DeducteeType, DeductorStatus, TdsNature};
use crate::pack::{PayerRule, TaxBase, WithinLimit, tds_rule};
use crate::regime::{LATER_BILLS, Regime, TDS_BY_HAND};

/// A certificate for deduction at a lower rate or none (1961 s.197; 2025 s.395).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LowerCertificate {
    /// The certificate number.
    pub number: String,
    /// The rate the certificate allows (zero for no deduction).
    pub rate: Rate,
    /// First day it is valid.
    pub from: Date,
    /// Last day it is valid.
    pub to: Date,
}

impl LowerCertificate {
    /// Whether the certificate covers `date`.
    pub fn covers(&self, date: Date) -> bool {
        date >= self.from && date <= self.to
    }

    /// Whether `new`, for the same nature, takes this one's place: it has the same number, or
    /// some day would be covered by both. A certificate of another period is kept, since the
    /// vouchers of its days are worked with it.
    #[must_use]
    pub fn replaced_by(&self, new: &Self) -> bool {
        self.number == new.number || (new.from <= self.to && self.from <= new.to)
    }
}

/// An earlier sum credited or paid to the same deductee in the same year.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EarlierCredit {
    /// The voucher it came from.
    pub id: String,
    /// Its date.
    pub date: Date,
    /// Its nature of payment.
    pub nature: TdsNature,
    /// The sum (the base TDS is worked on).
    pub amount: Paise,
    /// Whether tax was deducted on it.
    pub tds_deducted: bool,
}

/// What [`deduct_tds`] needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TdsInput {
    /// The voucher date.
    pub date: Date,
    /// The nature of payment.
    pub nature: TdsNature,
    /// The company's standing as a deductor.
    pub deductor: DeductorStatus,
    /// The deductee kind.
    pub deductee: DeducteeType,
    /// Whether the deductee has furnished a valid PAN.
    pub pan_furnished: bool,
    /// A lower-deduction certificate for this deductee and nature, if any.
    pub certificate: Option<LowerCertificate>,
    /// The sum on this voucher (the nature-of-payment ledger amounts, before GST).
    pub amount: Paise,
    /// Earlier sums to the same deductee; those outside this voucher's year are ignored.
    pub earlier: Vec<EarlierCredit>,
    /// Whether the company is a buyer for the purchase of goods in this year: its turnover from
    /// business exceeded ten crore rupees in the preceding year and it is not a person the
    /// Central Government has notified (1961 s.194Q Explanation; 2025 s.402(6)). `None`: not
    /// answered.
    pub buyer: Option<bool>,
    /// The company is a bank, a co-operative bank or a post office (interest limits).
    pub bank_payer: bool,
    /// For an individual payee, whether they are a senior citizen in the year (resident and
    /// sixty or more at any time in it); `None` when not recorded.
    pub senior_citizen: Option<bool>,
    /// Whether the deductee is a specified person this financial year (1961 s.206AB(3): the
    /// preceding year's return not filed within the time, with TDS and TCS of Rs 50,000 or
    /// more). Needed before 1-4-2025; `None`: not answered.
    pub non_filer: Option<bool>,
}

/// Where the rate came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RateBasis {
    /// The rate in the provision.
    Normal,
    /// The higher rate for a deductee without a PAN.
    NoPan,
    /// A lower-deduction certificate.
    LowerCertificate,
    /// The higher rate for a specified person who has not filed returns (1961 s.206AB for
    /// deduction, s.206CCA for collection; to 31-3-2025).
    NonFiler,
}

/// Whether tax is deducted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeductionStatus {
    /// Tax is deducted.
    Deducted,
    /// The sums have not crossed the threshold yet.
    BelowThreshold,
    /// The company is an individual or HUF within the turnover limit and need not deduct.
    NotRequired,
    /// The contractor carries goods in ten goods carriages or fewer and has declared so with its
    /// PAN, so nothing is deducted ([`transporter_working`]).
    Transporter,
}

/// Tax deducted now on an earlier bill that the threshold has caught up with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatchUp {
    /// The earlier voucher.
    pub id: String,
    /// Its date.
    pub date: Date,
    /// Its sum.
    pub amount: Paise,
    /// Tax on it.
    pub tax: Paise,
}

/// A part of a bill that an advance already paid (round s98): the advance's own deduction took
/// the tax on it, or, when `taxed` is false, no tax was deducted on the advance and the part is
/// worked with the bill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdvanceCover {
    /// The advance payment voucher.
    pub voucher: String,
    /// The advance's bill reference the bill is set against.
    pub name: String,
    /// The part of the bill the advance covers.
    pub amount: Paise,
    /// Whether tax was deducted on the advance (so it leaves this bill's base).
    pub taxed: bool,
}

/// An advance still open that a bill is not set against (round s98).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenAdvance {
    /// The advance payment voucher.
    pub voucher: String,
    /// The advance's bill reference.
    pub name: String,
    /// What of the advance no bill has used.
    pub amount: Paise,
}

/// Whether what a party paid back of an advance is counted among the year's sums, where a limit
/// turns on it. The Acts speak of the sums "credited or paid" in the year and do not say, so the
/// person does (round s111).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaidBack {
    /// The advance stays among the year's sums, whole.
    Counted,
    /// The part paid back is left out of them.
    LeftOut,
}

/// The engine's working for one voucher; stored with the voucher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TdsWorking {
    /// The Act.
    pub regime: Regime,
    /// The nature of payment.
    pub nature: TdsNature,
    /// The provision.
    pub section: String,
    /// Where the figures come from.
    pub citation: String,
    /// The deductee kind.
    pub deductee: DeducteeType,
    /// The rate applied.
    pub rate: Rate,
    /// Where the rate came from.
    pub rate_basis: RateBasis,
    /// The certificate number, when one was used.
    pub certificate: Option<String>,
    /// The sum on this voucher.
    pub base: Paise,
    /// The year's sums to this deductee for the threshold, this voucher included; the month's for
    /// a nature [`TdsNature::limited_by_month`].
    pub year_total: Paise,
    /// Tax on this voucher's sum.
    pub tax_on_bill: Paise,
    /// Tax on earlier bills caught up by the threshold.
    pub catch_up: Vec<CatchUp>,
    /// Tax on this bill plus the catch-up.
    pub total_tax: Paise,
    /// Whether tax is deducted.
    pub status: DeductionStatus,
    /// For a sum to a non-resident (1961 s.195; 2025 s.393(2) Sl. 17), the Part II working:
    /// income-tax, surcharge and cess, whose sum is [`TdsWorking::total_tax`]. `None` for a
    /// resident nature, and in workings stored before it was kept.
    #[serde(default)]
    pub non_resident: Option<crate::non_resident::NonResidentWorking>,
    /// For a bill set against advances (round s98), the parts they cover. Empty otherwise, and
    /// then left out of the stored text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub advance_cover: Vec<AdvanceCover>,
    /// Advances of the party that are still open and that this bill is not set against (round
    /// s98): each is counted as a sum of its own. Empty otherwise, and then left out of the
    /// stored text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open_advances: Vec<OpenAdvance>,
    /// On a voucher of several natures of payment (round s110), the duty ledger this nature's tax
    /// was credited to. `None` otherwise, and then left out of the stored text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duty_ledger: Option<LedgerId>,
    /// For a nature taxed on what the year's sums exceed a limit by ([`TaxBase::ExcessOver`]),
    /// the part of them the rate was applied to (round s110). `None` otherwise and in workings
    /// stored before it was kept, and then left out of the stored text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taxed: Option<Paise>,
    /// How this working counted what the party paid back of an advance of the year, once the person
    /// has said (round s111). `None` otherwise, and then left out of the stored text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid_back: Option<PaidBack>,
}

/// s.206AB and s.206CCA were omitted by the Finance Act 2025 from this date.
pub(crate) const NON_FILER_OMITTED: Date = time::macros::date!(2025 - 04 - 01);

/// The rate for a specified person who has not filed returns (1961 s.206AB for TDS, s.206CCA
/// for TCS), before [`NON_FILER_OMITTED`]: the higher of twice `normal` or five per cent (at
/// most `cap`), and the higher of that and the no-PAN rate already worked out in `worked`
/// (sub-section (2) of each). A certificate with it is refused; an unanswered year is refused.
pub(crate) fn non_filer_rate(
    date: Date,
    non_filer: Option<bool>,
    certificate: bool,
    normal: Rate,
    worked: (Rate, RateBasis),
    cap: Option<Decimal>,
) -> Outcome<(Rate, RateBasis)> {
    if date >= NON_FILER_OMITTED {
        return Outcome::Value(worked);
    }
    match non_filer {
        None => Outcome::unsupported(
            "Is the party a specified person (s.206AB / s.206CCA)",
            "Before 1-4-2025 a party that did not file the preceding year's return within the \
             time, with TDS and TCS of Rs 50,000 or more, is taxed at a higher rate; whether \
             this party was one in the year is not recorded.",
        ),
        Some(false) => Outcome::Value(worked),
        Some(true) if certificate => Outcome::unsupported(
            "Certificate for a specified person",
            "s.206AB and s.206CCA apply notwithstanding the Act's other provisions; which of \
             them and the certificate's rate governs is not worked out.",
        ),
        Some(true) => {
            let Some(twice) = normal.0.checked_mul(Decimal::TWO) else {
                return Outcome::unsupported("Specified person rate", "twice the rate overflows");
            };
            let mut higher = twice.max(Decimal::from(5));
            if let Some(cap) = cap {
                higher = higher.min(cap);
            }
            match worked {
                (no_pan, RateBasis::NoPan) if no_pan.0 > higher => {
                    Outcome::Value((no_pan, RateBasis::NoPan))
                }
                (
                    _,
                    RateBasis::Normal
                    | RateBasis::NoPan
                    | RateBasis::LowerCertificate
                    | RateBasis::NonFiler,
                ) => Outcome::Value((Rate(higher), RateBasis::NonFiler)),
            }
        }
    }
}

/// Works out the TDS on one voucher.
///
/// The rate is the certificate's when a lower-deduction certificate covers the date, else the
/// provision's, else (no PAN) the higher of the provision's and the no-PAN rate. Tax on each line
/// rounds half up to the paisa.
///
/// # Errors
///
/// [`TdsError::Invalid`] for a negative sum; [`TdsError::Money`] on overflow.
pub fn deduct_tds(input: &TdsInput) -> Result<Outcome<TdsWorking>, TdsError> {
    work(input, None)
}

/// As [`deduct_tds`] for the purchase of goods, taxed on what the year's sums exceed fifty lakh
/// rupees by, when the earlier bills took tax on `taxed_before` of that excess: this bill takes
/// what is left of it. Refused when more is left than the bill itself, since some of it was then
/// due on an earlier bill.
///
/// # Errors
///
/// As [`deduct_tds`].
pub fn deduct_tds_on_goods(
    input: &TdsInput,
    taxed_before: Paise,
) -> Result<Outcome<TdsWorking>, TdsError> {
    work(input, Some(taxed_before))
}

/// The working of a sum to a contractor who has declared, with its PAN, that it owns ten goods
/// carriages or fewer at any time in the year: no tax, whatever the sum (1961 s.194C(6); 2025
/// s.393(4) Table Sl. 8, as given in ICAI's chapter 13, 13.44 to 13.46,
/// resource.cdn.icai.org/94601bos-aps5939-ch13.pdf, read 2026-12-21, which has all three
/// conditions: the business of plying, hiring or leasing goods carriages, the ten carriages, and
/// the declaration with the PAN). Refused for any other nature and without a PAN.
///
/// # Errors
///
/// As [`deduct_tds`].
pub fn transporter_working(input: &TdsInput) -> Result<Outcome<TdsWorking>, TdsError> {
    if input.nature != TdsNature::Contractor || !input.pan_furnished {
        return Ok(Outcome::unsupported(
            "No deduction from a transporter",
            "The exemption is for payments to contractors, and only with the contractor's PAN.",
        ));
    }
    // Everything but the tax is as for any contractor; nothing is caught up.
    let mut plain = TdsInput {
        certificate: None,
        non_filer: Some(false),
        ..input.clone()
    };
    for e in &mut plain.earlier {
        e.tds_deducted = true;
    }
    let worked = match work(&plain, None)? {
        Outcome::Value(w) if w.status == DeductionStatus::NotRequired => {
            return Ok(Outcome::Value(w));
        }
        out @ (Outcome::Value(_) | Outcome::Unsupported(_)) => out,
    };
    Ok(worked.map(|w| TdsWorking {
        citation: match w.regime {
            Regime::Act1961 => "Income-tax Act 1961 s.194C(6)",
            Regime::Act2025 => "Income-tax Act 2025 s.393(4) Table Sl. 8",
        }
        .to_owned(),
        rate: Rate(Decimal::ZERO),
        tax_on_bill: Paise::ZERO,
        catch_up: Vec::new(),
        total_tax: Paise::ZERO,
        status: DeductionStatus::Transporter,
        ..w
    }))
}

#[allow(
    clippy::too_many_lines,
    reason = "one statutory test read top to bottom"
)]
fn work(input: &TdsInput, taxed_before: Option<Paise>) -> Result<Outcome<TdsWorking>, TdsError> {
    if input.amount.is_negative() {
        return Err(invalid("amount", "a sum for TDS cannot be negative"));
    }
    if input.earlier.iter().any(|e| e.amount.is_negative()) {
        return Err(invalid(
            "earlier",
            "an earlier sum for TDS cannot be negative",
        ));
    }
    let rule = match tds_rule(input.nature, input.date) {
        Outcome::Value(rule) => rule,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let (section, bank_limit) = match (rule.payer, input.bank_payer) {
        (PayerRule::Interest(bank), true) => {
            if !input.deductor.must_deduct() {
                return Ok(Outcome::unsupported(
                    format!("{}: a bank within the turnover limit", rule.section),
                    "The TDS details say the company is a bank, co-operative bank or post office \
                     and also an individual or HUF within the turnover limit; correct one of \
                     them.",
                ));
            }
            let senior = match input.deductee {
                DeducteeType::IndividualHuf => match input.senior_citizen {
                    Some(senior) => senior,
                    None => {
                        return Ok(Outcome::unsupported(
                            format!("{}: is the payee a senior citizen", rule.section),
                            "Interest paid by a bank, co-operative bank or post office has a \
                             higher limit for a senior citizen (a resident sixty or more at any \
                             time in the year). Record the party's date of birth, or that it is \
                             not an individual, in its TDS details.",
                        ));
                    }
                },
                DeducteeType::Company | DeducteeType::Firm | DeducteeType::Other => false,
            };
            if senior {
                (bank.senior_section, Some(bank.senior_limit))
            } else {
                (bank.other_section, Some(bank.other_limit))
            }
        }
        (PayerRule::Interest(_), false)
        | (PayerRule::SpecifiedPerson | PayerRule::Buyer | PayerRule::AnyPerson { .. }, _) => {
            (rule.section, None)
        }
    };
    let certificate = input.certificate.as_ref().filter(|c| c.covers(input.date));
    let (rate, rate_basis) = match (certificate, input.pan_furnished) {
        (Some(c), true) => (c.rate, RateBasis::LowerCertificate),
        (Some(_), false) => {
            return Ok(Outcome::unsupported(
                "Lower-deduction certificate without a PAN",
                "A certificate is issued against a PAN; enter the deductee's PAN or remove the \
                 certificate.",
            ));
        }
        (None, true) => (rule.rate_for(input.deductee), RateBasis::Normal),
        (None, false) => (
            rule.rate_for(input.deductee).max(rule.no_pan_rate),
            RateBasis::NoPan,
        ),
    };
    let (rate, rate_basis) = match non_filer_rate(
        input.date,
        input.non_filer,
        certificate.is_some(),
        rule.rate_for(input.deductee),
        (rate, rate_basis),
        None,
    ) {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };

    let year = FinancialYear::containing(input.date)?.period()?;
    // Rent has its limit "for a month or part of a month": only the month's sums count, and a
    // voucher is rent of the month of its date (rent of several months goes in one a month).
    let monthly = input.nature.limited_by_month();
    let mut same_year: Vec<&EarlierCredit> = input
        .earlier
        .iter()
        .filter(|e| year.contains(e.date) && e.date <= input.date)
        .filter(|e| !monthly || same_month(e.date, input.date))
        .collect();
    same_year.sort_by_key(|e| e.date);
    let own: Vec<&EarlierCredit> = same_year
        .iter()
        .copied()
        .filter(|e| e.nature == input.nature)
        .collect();
    let year_total = own
        .iter()
        .try_fold(input.amount, |acc, e| acc.checked_add(e.amount))?;

    let working = |status, tax_on_bill, catch_up: Vec<CatchUp>| -> Result<TdsWorking, TdsError> {
        let total_tax = catch_up
            .iter()
            .try_fold(tax_on_bill, |acc: Paise, c| acc.checked_add(c.tax))?;
        Ok(TdsWorking {
            regime: rule.regime,
            nature: input.nature,
            section: section.to_owned(),
            citation: rule.citation.to_owned(),
            deductee: input.deductee,
            rate,
            rate_basis,
            certificate: match rate_basis {
                RateBasis::LowerCertificate => certificate.map(|c| c.number.clone()),
                RateBasis::Normal | RateBasis::NoPan | RateBasis::NonFiler => None,
            },
            base: input.amount,
            year_total,
            tax_on_bill,
            catch_up,
            total_tax,
            status,
            non_resident: None,
            advance_cover: Vec::new(),
            open_advances: Vec::new(),
            duty_ledger: None,
            taxed: None,
            paid_back: None,
        })
    };

    let mut refused_above = None;
    let aggregate_limit = match (rule.payer, input.deductor.must_deduct()) {
        (PayerRule::Buyer, _) => match input.buyer {
            Some(true) => rule.aggregate_limit,
            Some(false) => {
                return Ok(Outcome::Value(working(
                    DeductionStatus::NotRequired,
                    Paise::ZERO,
                    Vec::new(),
                )?));
            }
            None => {
                return Ok(Outcome::unsupported(
                    format!("{}: is the company a buyer", rule.section),
                    "Only a buyer deducts on the purchase of goods: a company whose turnover \
                     from business exceeded ten crore rupees in the preceding year. Record \
                     whether the company is a buyer for this year in its TDS details.",
                ));
            }
        },
        (PayerRule::SpecifiedPerson | PayerRule::AnyPerson { .. }, true) => rule.aggregate_limit,
        (PayerRule::Interest(_), true) => bank_limit.or(rule.aggregate_limit),
        (PayerRule::SpecifiedPerson | PayerRule::Interest(_), false) => {
            return Ok(Outcome::Value(working(
                DeductionStatus::NotRequired,
                Paise::ZERO,
                Vec::new(),
            )?));
        }
        (PayerRule::AnyPerson { within_limit }, false) => match within_limit {
            WithinLimit::Aggregate(limit) => Some(limit),
            WithinLimit::RefusedAbove(limit, reason) => {
                refused_above = Some(reason);
                Some(limit)
            }
            WithinLimit::Unsettled(reason) => {
                return Ok(Outcome::unsupported(
                    format!("{} paid by an individual or HUF", rule.section),
                    reason,
                ));
            }
        },
    };

    if let TaxBase::ExcessOver(limit) = rule.base {
        let earlier_total = year_total.checked_sub(input.amount)?;
        if year_total <= limit {
            return Ok(Outcome::Value(working(
                DeductionStatus::BelowThreshold,
                Paise::ZERO,
                Vec::new(),
            )?));
        }
        // Of the year's excess, what the earlier bills took tax on (all of theirs unless told).
        let before = taxed_before.unwrap_or(limit.max(earlier_total).checked_sub(limit)?);
        let over = year_total
            .checked_sub(limit)?
            .checked_sub(before)?
            .max(Paise::ZERO);
        if over > input.amount {
            return Ok(Outcome::unsupported(
                format!("{}: tax not deducted on an earlier bill", rule.section),
                format!(
                    "The year's sums exceed the limit by {}, of which the earlier bills took tax \
                     on {}; the rest is more than this bill, so some of it was due on an \
                     earlier one.",
                    year_total.checked_sub(limit)?.to_rupees(),
                    before.to_rupees()
                ),
            ));
        }
        let tax_on_bill = percent_of(over, rate, RoundingRule::HalfUpToPaise)?;
        return Ok(Outcome::Value(TdsWorking {
            taxed: Some(over),
            ..working(DeductionStatus::Deducted, tax_on_bill, Vec::new())?
        }));
    }

    let single_crossed = rule.single_limit.is_some_and(|s| input.amount > s);
    let aggregate_crossed = aggregate_limit.is_some_and(|g| year_total > g);
    if let (Some(reason), true) = (refused_above, aggregate_crossed) {
        return Ok(Outcome::unsupported(
            format!("{} paid by an individual or HUF", rule.section),
            format!("{reason} {TDS_BY_HAND}"),
        ));
    }
    let no_threshold = rule.single_limit.is_none() && aggregate_limit.is_none();

    if let (Some(other), Some(limit)) = (rule.shares_threshold_with, aggregate_limit) {
        let others: Vec<&EarlierCredit> = same_year
            .iter()
            .copied()
            .filter(|e| e.nature == other)
            .collect();
        let combined = others
            .iter()
            .try_fold(year_total, |acc, e| acc.checked_add(e.amount))?;
        let other_untaxed = others.iter().any(|e| !e.tds_deducted);
        if combined > limit && (!aggregate_crossed || other_untaxed) {
            return Ok(Outcome::unsupported(
                format!("{} threshold shared with {}", rule.section, other.label()),
                format!(
                    "The {}'s {} and {} together exceed the threshold, and the Act's table \
                     gives the items one threshold; whether they are added is not settled by \
                     its text. {TDS_BY_HAND} {LATER_BILLS}",
                    if monthly { "month" } else { "year" },
                    input.nature.label(),
                    other.label()
                ),
            ));
        }
    }

    if !(no_threshold || single_crossed || aggregate_crossed) {
        return Ok(Outcome::Value(working(
            DeductionStatus::BelowThreshold,
            Paise::ZERO,
            Vec::new(),
        )?));
    }

    let tax_on_bill = percent_of(input.amount, rate, RoundingRule::HalfUpToPaise)?;
    let mut catch_up = Vec::new();
    if aggregate_crossed {
        for e in own.iter().filter(|e| !e.tds_deducted) {
            let same_version = match tds_rule(input.nature, e.date) {
                Outcome::Value(r) => r.from == rule.from,
                Outcome::Unsupported(_) => false,
            };
            if !same_version {
                return Ok(Outcome::unsupported(
                    "Catch-up on an earlier bill across a rule change".to_owned(),
                    format!(
                        "The earlier bill of {} falls under a different version of {} than this \
                         one, so its deduction is not worked out. {TDS_BY_HAND} {LATER_BILLS}",
                        e.date, rule.section
                    ),
                ));
            }
            if let (RateBasis::LowerCertificate, Some(c)) = (rate_basis, certificate)
                && !c.covers(e.date)
            {
                return Ok(Outcome::unsupported(
                    "Catch-up on an earlier bill outside the certificate".to_owned(),
                    format!(
                        "The certificate {} does not cover the earlier bill of {}, so the \
                         tax on that one is not worked out. {TDS_BY_HAND} {LATER_BILLS}",
                        c.number, e.date
                    ),
                ));
            }
            catch_up.push(CatchUp {
                id: e.id.clone(),
                date: e.date,
                amount: e.amount,
                tax: percent_of(e.amount, rate, RoundingRule::HalfUpToPaise)?,
            });
        }
    }
    Ok(Outcome::Value(working(
        DeductionStatus::Deducted,
        tax_on_bill,
        catch_up,
    )?))
}

fn same_month(a: Date, b: Date) -> bool {
    a.year() == b.year() && a.month() == b.month()
}

fn invalid(field: &str, reason: &str) -> TdsError {
    TdsError::Invalid {
        field: field.to_owned(),
        reason: reason.to_owned(),
    }
}
