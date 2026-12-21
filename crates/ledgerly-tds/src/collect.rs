//! TCS on one sale: 1961 s.206C(1) and (1C); 2025 s.394(1) Table Sl. 1 to 5 and 9. TCS on one
//! receipt for the sale of goods: 1961 s.206C(1H).
//!
//! Tax is collected on the amount payable by the buyer, at the time of debiting it to the
//! buyer's account or of receipt, whichever is earlier (1961 s.206C(1); 2025 s.394(1)(c)). These
//! natures have no threshold. On the sale of goods, tax is collected at the time of receipt on
//! the year's receipts above Rs 50 lakh ([`collect_tcs_on_receipt`]).

use ledgerly_core::{
    Date, Decimal, MoneyError, Outcome, Paise, Rate, RoundingRule, money_ops::percent_of,
};
use serde::{Deserialize, Serialize};

use crate::deduct::{LowerCertificate, RateBasis};
use crate::error::TdsError;
use crate::nature::{DeducteeType, TcsNature};
use crate::non_resident::{CESS_PERCENT, READ_UNTIL, SurchargeBand, surcharge_rate};
use crate::pack::tcs_rule;
use crate::regime::{Regime, TCS_BY_HAND};

/// What [`collect_tcs`] needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TcsInput {
    /// The voucher date.
    pub date: Date,
    /// The nature of goods.
    pub nature: TcsNature,
    /// The buyer kind.
    pub buyer: DeducteeType,
    /// Whether the buyer has furnished a valid PAN.
    pub pan_furnished: bool,
    /// Whether the buyer declared the goods are for manufacturing, processing or producing
    /// articles (1961 s.206C(1A); 2025 s.394(2)).
    pub manufacturing_declaration: bool,
    /// A lower-collection certificate, if any (1961 s.206C(9); 2025 s.395).
    pub certificate: Option<LowerCertificate>,
    /// The amount payable by the buyer, before TCS.
    pub amount: Paise,
    /// Whether the buyer is a specified person this financial year (1961 s.206CCA(3)). Needed
    /// before 1-4-2025; `None`: not answered.
    pub non_filer: Option<bool>,
}

/// Whether tax is collected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TcsStatus {
    /// Tax is collected.
    Collected,
    /// The buyer's manufacturing declaration takes the sale out of TCS.
    ManufacturingDeclaration,
    /// The year's receipts from the buyer are within the limit (s.206C(1H)).
    BelowThreshold,
    /// The buyer deducted TDS on the goods, so nothing is collected (s.206C(1H) second
    /// proviso).
    BuyerDeductedTds,
}

/// The engine's working for one sale; stored with the voucher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TcsWorking {
    /// The Act.
    pub regime: Regime,
    /// The nature of goods.
    pub nature: TcsNature,
    /// The provision.
    pub section: String,
    /// Where the figures come from.
    pub citation: String,
    /// The buyer kind.
    pub buyer: DeducteeType,
    /// The rate applied.
    pub rate: Rate,
    /// Where the rate came from.
    pub rate_basis: RateBasis,
    /// The certificate number, when one was used.
    pub certificate: Option<String>,
    /// The amount payable by the buyer, or the amount received, before TCS.
    pub base: Paise,
    /// The part of `base` the rate is applied to, where that is not all of it (the part above
    /// the limit, s.206C(1H)); `None`: all of `base`.
    #[serde(default)]
    pub taxed: Option<Paise>,
    /// The tax collected: for a buyer outside India, income-tax, surcharge and cess together.
    pub tax: Paise,
    /// Whether tax is collected.
    pub status: TcsStatus,
    /// For a buyer outside India whose tax is collected: the split of `tax`. Absent in workings
    /// stored before it was built (which carry no surcharge or cess), and for a buyer in India.
    #[serde(default)]
    pub abroad: Option<TcsAbroad>,
}

/// The split of the tax collected from a buyer outside India: Finance Act 2023 s.2(8) and (12),
/// Finance (No. 2) Act 2024 s.2(8) and (12), Finance Act 2025 s.2(8) and (12), Finance Act 2026
/// s.3(9) and (16) (see [`collect_tcs_abroad`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TcsAbroad {
    /// Tax at the rate of the section.
    pub income_tax: Paise,
    /// The surcharge rate, in per cent of the tax.
    pub surcharge_rate: Rate,
    /// Surcharge.
    pub surcharge: Paise,
    /// Health and Education Cess, 4% of tax and surcharge.
    pub cess: Paise,
}

/// What a sale to a buyer outside India needs besides [`TcsInput`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TcsAbroadInput {
    /// The amounts already collected on, or taxed, from this buyer earlier in the same financial
    /// year (the sums "collected" so far).
    pub year_so_far: Paise,
    /// The buyer's answer: whether the year's sums collected or likely to be collected stay
    /// within the first surcharge threshold (Rs 50 lakh; Rs 1 crore for a firm or company).
    /// `None`: not answered.
    pub within_surcharge_threshold: Option<bool>,
    /// When they do not stay within it, the band they fall in.
    pub past_threshold: Option<SurchargeBand>,
}

/// Works out the TCS on one sale.
///
/// Without a PAN the rate is the higher of twice the rate or 5%, not above 20% (1961 s.206CC(1);
/// 2025 s.397(2)(b)(ii)). Tax rounds half up to the paisa.
///
/// # Errors
///
/// [`TdsError::Invalid`] for a negative amount; [`TdsError::Money`] on overflow.
pub fn collect_tcs(input: &TcsInput) -> Result<Outcome<TcsWorking>, TdsError> {
    if input.amount.is_negative() {
        return Err(TdsError::Invalid {
            field: "amount".to_owned(),
            reason: "an amount for TCS cannot be negative".to_owned(),
        });
    }
    let rule = match tcs_rule(input.nature, input.date) {
        Outcome::Value(rule) => rule,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let certificate = input.certificate.as_ref().filter(|c| c.covers(input.date));
    let (rate, rate_basis) = match (certificate, input.pan_furnished) {
        (Some(c), true) => (c.rate, RateBasis::LowerCertificate),
        (Some(_), false) => {
            return Ok(Outcome::unsupported(
                "Lower-collection certificate without a PAN",
                "A certificate is issued against a PAN; enter the buyer's PAN or remove the \
                 certificate.",
            ));
        }
        (None, true) => (rule.rate, RateBasis::Normal),
        (None, false) => {
            let twice = rule
                .rate
                .0
                .checked_mul(Decimal::TWO)
                .ok_or(MoneyError::Overflow)?;
            let rate = twice.max(Decimal::from(5)).min(Decimal::from(20));
            (Rate(rate), RateBasis::NoPan)
        }
    };
    let (rate, rate_basis) = match crate::deduct::non_filer_rate(
        input.date,
        input.non_filer,
        certificate.is_some(),
        rule.rate,
        (rate, rate_basis),
        Some(Decimal::from(20)),
    ) {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let declared =
        input.manufacturing_declaration && input.nature.manufacturing_declaration_applies();
    let (status, tax) = if declared {
        (TcsStatus::ManufacturingDeclaration, Paise::ZERO)
    } else {
        (
            TcsStatus::Collected,
            percent_of(input.amount, rate, RoundingRule::HalfUpToPaise)?,
        )
    };
    Ok(Outcome::Value(TcsWorking {
        regime: rule.regime,
        nature: input.nature,
        section: rule.section.to_owned(),
        citation: rule.citation.to_owned(),
        buyer: input.buyer,
        rate,
        rate_basis,
        certificate: certificate_number(rate_basis, certificate),
        base: input.amount,
        taxed: None,
        tax,
        status,
        abroad: None,
    }))
}

/// Works out the TCS on one sale to a buyer outside India.
///
/// The tax is [`collect_tcs`]'s, increased by a surcharge on a non-resident buyer by its kind and
/// by the year's amounts collected or likely to be collected (Finance Act 2023 s.2(8) for
/// 2023-24, Finance (No. 2) Act 2024 s.2(8), Finance Act 2025 s.2(8), Finance Act 2026 s.3(9) for
/// the 2025 Act s.394(1); read 2026-12-18 at wm.incometaxindia.gov.in/w/section-2-132, -134,
/// -135 and /web/guest/w/section-3-257), and then by the 4% Health and Education Cess on tax and
/// surcharge, from which only a domestic company or a resident is left out (s.2(12) proviso,
/// 2026 s.3(17)(i)). The bands are those of [`SurchargeBand`], with the same refusals as for tax
/// deducted from a non-resident: a payee past Rs 2 crore, and a buyer that is neither an
/// individual or HUF, a firm nor a company. Each amount rounds half up to the paisa.
///
/// Refused, because no source read says how they are collected from a non-resident: the sale of
/// goods (s.206C(1H)), a buyer without a PAN, a specified person and a lower-collection
/// certificate. A date after 31 March 2027 is refused: no Finance Act has been read.
///
/// # Errors
///
/// [`TdsError::Invalid`] for a negative amount; [`TdsError::Money`] on overflow.
pub fn collect_tcs_abroad(
    input: &TcsInput,
    abroad: &TcsAbroadInput,
) -> Result<Outcome<TcsWorking>, TdsError> {
    if input.date > READ_UNTIL {
        return Ok(Outcome::unsupported(
            "TCS on a sale to a buyer outside India in 2027-28 or later",
            "The surcharge comes from the Finance Act of each year; Ledgerly has read them up to \
             2026-27.",
        ));
    }
    if input.nature == TcsNature::SaleOfGoods {
        return Ok(Outcome::unsupported(
            "TCS on goods sold to a buyer outside India",
            format!(
                "Whether s.206C(1H) collects on goods sold to a buyer outside India is not \
                 worked out. {TCS_BY_HAND}"
            ),
        ));
    }
    let mut working = match collect_tcs(input)? {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    match working.rate_basis {
        RateBasis::Normal => {}
        RateBasis::NoPan | RateBasis::NonFiler | RateBasis::LowerCertificate => {
            return Ok(Outcome::unsupported(
                "TCS from a buyer outside India without a PAN, at a specified person's rate or \
                 under a certificate",
                format!(
                    "How tax is collected from a buyer outside India then is not worked out. \
                     {TCS_BY_HAND}"
                ),
            ));
        }
    }
    if working.status != TcsStatus::Collected {
        return Ok(Outcome::Value(working));
    }
    let year_total = abroad.year_so_far.checked_add(input.amount)?;
    let rate = match surcharge_rate(
        &working.section,
        (
            "the buyer's TCS role form (TDS and TCS screen, T, Company and ledgers tab, Enter on \
             the buyer)",
            TCS_BY_HAND,
        ),
        (input.buyer, year_total),
        (abroad.within_surcharge_threshold, abroad.past_threshold),
    ) {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let income_tax = working.tax;
    let surcharge = percent_of(income_tax, rate, RoundingRule::HalfUpToPaise)?;
    let before_cess = income_tax.checked_add(surcharge)?;
    let cess = percent_of(
        before_cess,
        Rate(Decimal::from(CESS_PERCENT)),
        RoundingRule::HalfUpToPaise,
    )?;
    working.tax = before_cess.checked_add(cess)?;
    working.abroad = Some(TcsAbroad {
        income_tax,
        surcharge_rate: rate,
        surcharge,
        cess,
    });
    Ok(Outcome::Value(working))
}

/// The number of the certificate the rate came from, if it did.
fn certificate_number(
    rate_basis: RateBasis,
    certificate: Option<&LowerCertificate>,
) -> Option<String> {
    match rate_basis {
        RateBasis::LowerCertificate => certificate.map(|c| c.number.clone()),
        RateBasis::Normal | RateBasis::NoPan | RateBasis::NonFiler => None,
    }
}

/// What [`collect_tcs_on_receipt`] needs: one receipt from a buyer of goods (1961 s.206C(1H)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptTcsInput {
    /// The receipt date.
    pub date: Date,
    /// The buyer kind.
    pub buyer: DeducteeType,
    /// Whether the buyer has furnished a valid PAN.
    pub pan_furnished: bool,
    /// Whether the company is a seller this financial year: its turnover exceeded ten crore
    /// rupees in the preceding year (s.206C(1H) Explanation (b)). `None`: not answered.
    pub seller: Option<bool>,
    /// Whether the buyer is a specified person this financial year (s.206CCA(3): it has not
    /// filed the preceding year's return within the time and its TDS and TCS were Rs 50,000 or
    /// more). `None`: not answered.
    pub non_filer: Option<bool>,
    /// The buyer is liable to deduct TDS on the goods and has deducted it (second proviso).
    pub buyer_deducted_tds: bool,
    /// A lower-collection certificate, if any (s.206C(9)).
    pub certificate: Option<LowerCertificate>,
    /// The amounts received from this buyer earlier in the financial year.
    pub earlier: Paise,
    /// The amount received, before TCS.
    pub amount: Paise,
}

/// Rs 50 lakh: s.206C(1H) collects on the consideration above it in the year.
const SALE_OF_GOODS_LIMIT: Paise = Paise::new(5_000_000 * 100);
/// The third proviso to s.206C(1H) (Act 7 of 2025): nothing applies from this date.
const SALE_OF_GOODS_OMITTED: Date = time::macros::date!(2025 - 04 - 01);

/// s.206C(9) named sub-section (1H) from this date (Act 15 of 2024); before it a certificate
/// could not lower TCS on a receipt.
const RECEIPT_CERTIFICATES_FROM: Date = time::macros::date!(2024 - 10 - 01);

/// Works out the TCS on one receipt for the sale of goods (1961 s.206C(1H)), or `None` where
/// the sub-section does not apply: on or after 1 April 2025, or when the company is not a seller.
///
/// Tax is 0.1 per cent of the part of the year's receipts above Rs 50 lakh that this receipt
/// brings; without a PAN the higher of twice the rate or 1 per cent (first proviso with
/// s.206CC(1)). Nothing is collected where the buyer has deducted TDS on the goods.
///
/// # Errors
///
/// [`TdsError::Invalid`] for a negative amount; [`TdsError::Money`] on overflow.
pub fn collect_tcs_on_receipt(
    input: &ReceiptTcsInput,
) -> Result<Outcome<Option<TcsWorking>>, TdsError> {
    if input.amount.is_negative() || input.earlier.is_negative() {
        return Err(TdsError::Invalid {
            field: "amount".to_owned(),
            reason: "an amount received for TCS cannot be negative".to_owned(),
        });
    }
    if input.date >= SALE_OF_GOODS_OMITTED {
        return Ok(Outcome::Value(None));
    }
    let rule = match tcs_rule(TcsNature::SaleOfGoods, input.date) {
        Outcome::Value(rule) => rule,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    match input.seller {
        None => {
            return Ok(Outcome::unsupported(
                "TCS on the sale of goods without the seller answer",
                "Answer whether the company's turnover exceeded Rs 10 crore in the preceding \
                 financial year (s.206C(1H) Explanation (b)) on the TCS details.",
            ));
        }
        Some(false) => return Ok(Outcome::Value(None)),
        Some(true) => {}
    }
    // s.206C(9) named sub-section (1H) only from 1-10-2024: before it a certificate the buyer
    // holds is refused in `receipt_rate`.
    let certificate = input.certificate.as_ref().filter(|c| c.covers(input.date));
    let Some(non_filer) = input.non_filer else {
        return Ok(Outcome::unsupported(
            "TCS on the sale of goods without the specified-person answer",
            "Whether the buyer is a specified person this financial year (s.206CCA(3): the \
             preceding year's return not filed within the time, with TDS and TCS of Rs 50,000 \
             or more) is not recorded; it sets the rate.",
        ));
    };
    let (rate, rate_basis) = match receipt_rate(
        input.date,
        rule.rate,
        certificate,
        input.pan_furnished,
        non_filer,
    )? {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let total = input.earlier.checked_add(input.amount)?;
    let over = |p: Paise| -> Result<Paise, TdsError> {
        let excess = p.checked_sub(SALE_OF_GOODS_LIMIT)?;
        Ok(if excess.is_negative() {
            Paise::ZERO
        } else {
            excess
        })
    };
    let taxed = over(total)?.checked_sub(over(input.earlier)?)?;
    let (status, tax) = if input.buyer_deducted_tds {
        (TcsStatus::BuyerDeductedTds, Paise::ZERO)
    } else if taxed.is_zero() {
        (TcsStatus::BelowThreshold, Paise::ZERO)
    } else {
        (
            TcsStatus::Collected,
            percent_of(taxed, rate, RoundingRule::HalfUpToPaise)?,
        )
    };
    Ok(Outcome::Value(Some(TcsWorking {
        regime: rule.regime,
        nature: TcsNature::SaleOfGoods,
        section: rule.section.to_owned(),
        citation: rule.citation.to_owned(),
        buyer: input.buyer,
        rate,
        rate_basis,
        certificate: certificate_number(rate_basis, certificate),
        base: input.amount,
        taxed: Some(taxed),
        tax,
        status,
        abroad: None,
    })))
}

/// The rate of a receipt: a certificate's (with a PAN), the rule's, or without a PAN the higher
/// of twice the rate or 1 per cent, at most 20 (s.206CC(1)). From a specified person, the higher
/// of twice the rate or 5 per cent, at most 20 (s.206CCA(1)), and with no PAN the higher of that
/// and the s.206CC rate (s.206CCA(2)). A certificate on a receipt dated before 1-10-2024 is
/// refused: s.206C(9) did not name sub-section (1H) until then.
fn receipt_rate(
    date: Date,
    rate: Rate,
    certificate: Option<&LowerCertificate>,
    pan_furnished: bool,
    non_filer: bool,
) -> Result<Outcome<(Rate, RateBasis)>, TdsError> {
    if certificate.is_some() && date < RECEIPT_CERTIFICATES_FROM {
        return Ok(Outcome::unsupported(
            "Lower-collection certificate on a receipt before 1-10-2024",
            "s.206C(9) covered TCS at receipt (s.206C(1H)) only from 1-10-2024; a certificate \
             recorded for this buyer cannot lower the TCS on an earlier receipt. Correct the \
             certificate's dates or remove it.",
        ));
    }
    let twice = rate
        .0
        .checked_mul(Decimal::TWO)
        .ok_or(MoneyError::Overflow)?;
    if non_filer {
        if certificate.is_some() {
            return Ok(Outcome::unsupported(
                "Lower-collection certificate for a specified person",
                "s.206CCA applies notwithstanding the Act's other provisions; which of it and the \
                 certificate's rate governs is not worked out.",
            ));
        }
        let mut higher = twice.max(Decimal::from(5)).min(Decimal::from(20));
        if !pan_furnished {
            higher = higher.max(twice.max(Decimal::ONE).min(Decimal::from(20)));
        }
        return Ok(Outcome::Value((Rate(higher), RateBasis::NonFiler)));
    }
    Ok(Outcome::Value(match (certificate, pan_furnished) {
        (Some(c), true) => (c.rate, RateBasis::LowerCertificate),
        (Some(_), false) => {
            return Ok(Outcome::unsupported(
                "Lower-collection certificate without a PAN",
                "A certificate is issued against a PAN; enter the buyer's PAN or remove the \
                 certificate.",
            ));
        }
        (None, true) => (rate, RateBasis::Normal),
        (None, false) => (
            Rate(twice.max(Decimal::ONE).min(Decimal::from(20))),
            RateBasis::NoPan,
        ),
    }))
}
