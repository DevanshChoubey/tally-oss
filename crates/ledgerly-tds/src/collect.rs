//! TCS on one sale: 1961 s.206C(1) and (1C); 2025 s.394(1) Table Sl. 1 to 5 and 9.
//!
//! Tax is collected on the amount payable by the buyer, at the time of debiting it to the
//! buyer's account or of receipt, whichever is earlier (1961 s.206C(1); 2025 s.394(1)(c)). These
//! natures have no threshold.

use ledgerly_core::{
    Date, Decimal, MoneyError, Outcome, Paise, Rate, RoundingRule, money_ops::percent_of,
};
use serde::{Deserialize, Serialize};

use crate::deduct::{LowerCertificate, RateBasis};
use crate::error::TdsError;
use crate::nature::{DeducteeType, TcsNature};
use crate::pack::tcs_rule;
use crate::regime::Regime;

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
}

/// Whether tax is collected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TcsStatus {
    /// Tax is collected.
    Collected,
    /// The buyer's manufacturing declaration takes the sale out of TCS.
    ManufacturingDeclaration,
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
    /// The amount payable by the buyer, before TCS.
    pub base: Paise,
    /// The tax collected.
    pub tax: Paise,
    /// Whether tax is collected.
    pub status: TcsStatus,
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
        certificate: match rate_basis {
            RateBasis::LowerCertificate => certificate.map(|c| c.number.clone()),
            RateBasis::Normal | RateBasis::NoPan => None,
        },
        base: input.amount,
        tax,
        status,
    }))
}
