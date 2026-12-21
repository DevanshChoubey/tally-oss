//! Tax deducted on a sum paid to a non-resident: 1961 s.195, and from 1 April 2026 the
//! Income-tax Act 2025 s.393(2) Table Sl. 17.
//!
//! Only the lines the books and the party's answers settle are built: "the whole of the other
//! income" of Part II of the First Schedule to the Finance Act of the year, and from round s58
//! interest in foreign currency, royalty, fees for technical services and dividends, and from
//! round s59 a non-resident Indian's investment income (see [`NonResidentIncome`]), with the
//! surcharge
//! the party's answers settle (within the first threshold, or a band past it that the text gives
//! one rate for), no treaty claimed, with or without a PAN (round s55). Everything else is
//! [`Outcome::Unsupported`].

use ledgerly_core::{Date, Decimal, Outcome, Paise, Rate, RoundingRule, money_ops::percent_of};
use serde::{Deserialize, Serialize};

use crate::deduct::NON_FILER_OMITTED;
use crate::error::TdsError;
use crate::nature::DeducteeType;
use crate::regime::{FY_2024_25_START, Regime, TDS_BY_HAND, regime_for};

/// The kind of income a sum to a non-resident is, as a line of Part II of the First Schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NonResidentIncome {
    /// Chargeable in India and none of interest, royalty, fees for technical services,
    /// dividend, capital gains, winnings or investment income: Part II item 1(b)(i)(O) and
    /// 1(b)(ii)(N) "the whole of the other income", item 2(b)(xiv) "any other income".
    OtherIncome,
    /// Interest payable by Government or an Indian concern on money borrowed or debt incurred in
    /// foreign currency, other than interest under 1961 s.194LB or s.194LC (2025 Act s.393(2)
    /// Table Sl. 2 to 5): Part II items 1(b)(i)(F), 1(b)(ii)(A), 2(b)(iv), 20%.
    ForeignCurrencyInterest,
    /// Royalty payable by Government or an Indian concern for a copyright in a book or for
    /// computer software (1961 s.115A(1A) provisos; 2025 Act s.207(3)), or under an agreement
    /// approved by the Central Government or under the industrial policy, the agreement made
    /// after 31 March 1976: items 1(b)(i)(G)-(H), 1(b)(ii)(B)-(C), 2(b)(v), 2(b)(vi)(B), 20%.
    Royalty,
    /// Royalty as [`NonResidentIncome::Royalty`] under an agreement made after 31 March 1961 but
    /// before 1 April 1976: a foreign company's item 2(b)(vi)(A), 50%.
    RoyaltyAgreementBefore1976,
    /// Fees for technical services payable by Government or an Indian concern under an agreement
    /// approved as for royalty, made after 31 March 1976: items 1(b)(i)(I), 1(b)(ii)(D),
    /// 2(b)(vii)(B), 20%.
    TechnicalServices,
    /// Fees for technical services under an agreement made after 29 February 1964 but before
    /// 1 April 1976: a foreign company's item 2(b)(vii)(A), 50%.
    TechnicalServicesAgreementBefore1976,
    /// Dividend referred to in the proviso to 1961 s.115A(1)(a)(A) (2025 Act s.207(1) Table
    /// Sl. 2, a dividend received from a unit in an International Financial Services Centre):
    /// items 1(b)(i)(M), 1(b)(ii)(L), 2(b)(xii), 10%.
    DividendProviso,
    /// Investment income of a non-resident Indian (1961 Chapter XII-A; 2025 Act s.212): any income
    /// derived from a foreign exchange asset (shares in an Indian company, debentures of or
    /// deposits with an Indian public company, or Central Government securities, acquired in
    /// convertible foreign exchange), of an individual, not a resident, who is a citizen of India
    /// or a person of Indian origin: item 1(b)(i)(A), 20%. No line for any other payee.
    InvestmentIncome,
    /// Any other dividend (2025 Act s.207(1) Table Sl. 1): items 1(b)(i)(N), 1(b)(ii)(M),
    /// 2(b)(xiii), 20%.
    OtherDividend,
}

/// The band of the sums paid or likely to be paid to the payee in the year and subject to the
/// deduction, past the first surcharge threshold (Part II, "Surcharge on income-tax").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurchargeBand {
    /// Over Rs 50 lakh, up to Rs 1 crore.
    Over50LakhTo1Crore,
    /// Over Rs 1 crore, up to Rs 2 crore.
    Over1CroreTo2Crore,
    /// Over Rs 2 crore, up to Rs 10 crore.
    Over2CroreTo10Crore,
    /// Over Rs 10 crore.
    Over10Crore,
}

/// The party's answers to the facts the books do not hold.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NonResidentAnswers {
    /// The Part II line the sum falls under; `None` when not answered.
    pub income: Option<NonResidentIncome>,
    /// Whether the payee claims a tax treaty rate (s.90 or s.90A; 2025 Act s.159).
    pub treaty_claimed: Option<bool>,
    /// Whether the sums paid or likely to be paid to the payee in the year, and subject to
    /// the deduction, stay within the first surcharge threshold for its kind.
    pub within_surcharge_threshold: Option<bool>,
    /// When they do not stay within it, the band they fall in (round s54); `None` when not
    /// answered. Absent in answers saved before it was asked.
    #[serde(default)]
    pub past_threshold: Option<SurchargeBand>,
}

/// One sum to a non-resident.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NonResidentInput {
    /// Date of credit or payment, whichever is earlier.
    pub date: Date,
    /// The payee's kind; [`DeducteeType::Company`] is a foreign company here.
    pub deductee: DeducteeType,
    /// The sum.
    pub amount: Paise,
    /// Whether the payee has furnished a PAN.
    pub pan_furnished: bool,
    /// Sums already credited or paid to the payee in the same year and subject to the
    /// deduction, from the books.
    pub year_so_far: Paise,
    /// The party's answers.
    pub answers: NonResidentAnswers,
    /// For 2023-24 or 2024-25, whether the payee is a specified person under 1961 s.206AB (for a
    /// non-resident, only one with a permanent establishment in India); `None` when not
    /// answered. Not read from 1 April 2025, when s.206AB was omitted.
    pub non_filer: Option<bool>,
}

/// The deduction on one sum to a non-resident.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NonResidentWorking {
    /// The Act governing the date.
    pub regime: Regime,
    /// The provision: `195` under the 1961 Act, `393(2) Sl. 17` under the 2025 Act.
    pub provision: String,
    /// The Part II line the sum was worked under, as the party answered it.
    pub income: NonResidentIncome,
    /// The Part II rate.
    pub rate: Rate,
    /// Income-tax at that rate.
    pub income_tax: Paise,
    /// Surcharge (nil within the first threshold).
    pub surcharge: Paise,
    /// Health and Education Cess, 4% of income-tax and surcharge.
    pub cess: Paise,
    /// Income-tax, surcharge and cess.
    pub total: Paise,
    /// Whether the payee had not furnished a PAN, so the deduction is under 1961 s.206AA(1)
    /// (2025 Act s.397(2)(b)(i)) at the higher of the rates in force and 20% (round s55). Absent
    /// in workings stored before.
    #[serde(default)]
    pub without_pan: bool,
}

/// Last day a read Finance Act gives Part II rates for (Finance Act 2026: tax year 2026-27).
pub(crate) const READ_UNTIL: Date = time::macros::date!(2027 - 03 - 31);

/// Health and Education Cess on income-tax and surcharge (Finance Act 2023 s.2(12), read
/// 2026-12-08 at incometaxindia.gov.in/finance-acts; Finance (No. 2) Act 2024 s.2(12); Finance
/// Act 2025 s.2(12); Finance Act 2026 s.3(16)).
pub(crate) const CESS_PERCENT: i64 = 4;

/// The least rate without a PAN on a sum to a non-resident other than under s.393(1) Sl. 8(ii)
/// and 8(v): 1961 s.206AA(1)(iii), 2025 Act s.397(2)(b)(i)(C).
const NO_PAN_FLOOR_PERCENT: i64 = 20;

/// Works out the deduction on one sum to a non-resident.
///
/// The rate is Part II of the First Schedule to the Finance Act of the year: 30% on the whole of
/// the other income of a person other than a company (items 1(b)(i)(O) and 1(b)(ii)(N)) and 35%
/// on any other income of a foreign company (item 2(b)(xiv); 40% in 2023-24 under the Finance
/// Act 2023, wm.incometaxindia.gov.in/w/first-schedule-102, read 2026-12-08), and for the lines
/// of round s58 the rate each [`NonResidentIncome`] variant names, the same in 2023-24, 2024-25,
/// 2025-26 and 2026-27. Surcharge is nil while the year's sums stay within fifty lakh rupees (an individual,
/// HUF or any other person) or one crore rupees (a firm or a foreign company); beyond that it is
/// the rate of the band the party answered ([`SurchargeBand`]), where the text settles it, and
/// refused otherwise. Cess is 4% of tax and surcharge. Each amount rounds half up to the paisa.
///
/// # Errors
///
/// [`TdsError::Invalid`] for a negative sum; [`TdsError::Money`] on overflow.
#[allow(
    clippy::too_many_lines,
    reason = "one statutory test read top to bottom, like deduct_tds"
)]
pub fn deduct_non_resident(
    input: &NonResidentInput,
) -> Result<Outcome<NonResidentWorking>, TdsError> {
    if input.amount.is_negative() || input.year_so_far.is_negative() {
        return Err(TdsError::Invalid {
            field: "amount".to_owned(),
            reason: "a sum for TDS cannot be negative".to_owned(),
        });
    }
    let regime = match regime_for(input.date) {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    if input.date > READ_UNTIL {
        return Ok(Outcome::unsupported(
            "TDS on a sum to a non-resident in 2027-28 or later",
            "The rates in force come from the Finance Act of each year; Ledgerly has read them \
             up to 2026-27.",
        ));
    }
    let provision = match regime {
        Regime::Act1961 => "195",
        Regime::Act2025 => "393(2) Sl. 17",
    };
    let a = input.answers;
    let Some(income) = a.income else {
        return Ok(Outcome::unsupported(
            format!("{provision}: the kind of income"),
            format!(
                "A sum to a party outside India is deducted under s.{provision}. Answer in the \
                 party's TDS details which kind of income the sum is; other income, interest in \
                 foreign currency, royalty, fees for technical services, dividends and a \
                 non-resident Indian's investment income are worked out (capital gains and \
                 winnings are not)."
            ),
        ));
    };
    match a.treaty_claimed {
        None => {
            return Ok(Outcome::unsupported(
                format!("{provision}: is a treaty rate claimed"),
                "The rate in force is the treaty rate where a tax treaty applies (1961 \
                 s.2(37A)(iii)). Answer in the party's TDS details whether the payee claims one.",
            ));
        }
        Some(true) => {
            return Ok(Outcome::unsupported(
                format!("{provision}: a treaty rate"),
                format!("Treaty rates are not worked out. {TDS_BY_HAND}"),
            ));
        }
        Some(false) => {}
    }
    if input.date < NON_FILER_OMITTED {
        match input.non_filer {
            None => {
                return Ok(Outcome::unsupported(
                    format!("{provision}: s.206AB specified person"),
                    "Before 1 April 2025 a payee with a permanent establishment in India who has \
                     not filed returns is a specified person under s.206AB. Answer in the \
                     party's TDS details whether it is one.",
                ));
            }
            Some(true) => {
                return Ok(Outcome::unsupported(
                    format!("{provision}: s.206AB higher rate"),
                    format!(
                        "The higher rate for a specified person on a sum to a non-resident is not \
                         worked out. {TDS_BY_HAND}"
                    ),
                ));
            }
            Some(false) => {}
        }
    }
    // Without a PAN, 1961 s.206AA(1) (2025 Act s.397(2)(b)(i)) deducts at the higher of the
    // provision's rate, the rates in force and 20% (5% only for s.393(1) Sl. 8(ii) and 8(v)).
    // s.195 deducts at the rates in force: other income 30% or 35%, interest, royalty, fees for
    // technical services and other dividend 20%, and the pre-1976 agreements 50%, none below 20%;
    // the dividend under the proviso, 10%, is below it and is refused below. The
    // non-resident exceptions (s.206AA(7), s.397(2)(c)) lift only the 20% floor, so whether
    // one applies does not change the figure (wm.incometaxindia.gov.in/w/section-206aa-16 and
    // /w/section-397-6, read 2026-12-08; for 2023-24 s.206AA as in 2023, section-206aa-13, read
    // 2026-12-08 in round s60, sets the same 20%). A new line below 20% must compare with it here.
    let without_pan = !input.pan_furnished;
    let year_total = input.year_so_far.checked_add(input.amount)?;
    let surcharge_rate = match surcharge_rate(
        provision,
        ("the party's TDS details", TDS_BY_HAND),
        (input.deductee, year_total),
        (a.within_surcharge_threshold, a.past_threshold),
    ) {
        Outcome::Value(rate) => rate,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let rate = match (income, input.deductee) {
        (
            NonResidentIncome::OtherIncome,
            DeducteeType::IndividualHuf | DeducteeType::Firm | DeducteeType::Other,
        ) => Rate(Decimal::from(30)),
        // Finance Act 2023 Part II item 2(b)(xiv): 40% for 2023-24; 35% from 2024-25.
        (NonResidentIncome::OtherIncome, DeducteeType::Company) => {
            Rate(Decimal::from(if input.date < FY_2024_25_START {
                40
            } else {
                35
            }))
        }
        (
            NonResidentIncome::ForeignCurrencyInterest
            | NonResidentIncome::Royalty
            | NonResidentIncome::TechnicalServices
            | NonResidentIncome::OtherDividend,
            _,
        ) => Rate(Decimal::from(20)),
        (NonResidentIncome::DividendProviso, _) => Rate(Decimal::from(10)),
        (NonResidentIncome::InvestmentIncome, DeducteeType::IndividualHuf) => {
            Rate(Decimal::from(20))
        }
        (
            NonResidentIncome::InvestmentIncome,
            DeducteeType::Firm | DeducteeType::Company | DeducteeType::Other,
        ) => {
            return Ok(Outcome::unsupported(
                format!("{provision}: investment income of a payee that is not an individual"),
                "Part II has an investment income line only for a non-resident Indian, an \
                 individual who is a citizen of India or a person of Indian origin; correct the \
                 kind of income or the payee's kind.",
            ));
        }
        (
            NonResidentIncome::RoyaltyAgreementBefore1976
            | NonResidentIncome::TechnicalServicesAgreementBefore1976,
            DeducteeType::Company,
        ) => Rate(Decimal::from(50)),
        (
            NonResidentIncome::RoyaltyAgreementBefore1976
            | NonResidentIncome::TechnicalServicesAgreementBefore1976,
            DeducteeType::IndividualHuf | DeducteeType::Firm | DeducteeType::Other,
        ) => {
            return Ok(Outcome::unsupported(
                format!("{provision}: an agreement made before 1 April 1976"),
                "Part II splits royalty and fees for technical services by the agreement's date \
                 (before 1 April 1976) only for a foreign company; for any other payee the line \
                 read does not name such an agreement, so the rate is not worked out.",
            ));
        }
    };
    if without_pan && rate.0 < Decimal::from(NO_PAN_FLOOR_PERCENT) {
        return Ok(Outcome::unsupported(
            format!("{provision}: a non-resident without a PAN"),
            "The rate is below the 20% floor for a missing PAN, whose non-resident exceptions \
             are not worked out; enter the payee's PAN.",
        ));
    }
    let income_tax = percent_of(input.amount, rate, RoundingRule::HalfUpToPaise)?;
    let surcharge = percent_of(income_tax, surcharge_rate, RoundingRule::HalfUpToPaise)?;
    let cess = percent_of(
        income_tax.checked_add(surcharge)?,
        Rate(Decimal::from(CESS_PERCENT)),
        RoundingRule::HalfUpToPaise,
    )?;
    let total = income_tax.checked_add(surcharge)?.checked_add(cess)?;
    Ok(Outcome::Value(NonResidentWorking {
        regime,
        provision: provision.to_owned(),
        income,
        rate,
        income_tax,
        surcharge,
        cess,
        total,
        without_pan,
    }))
}

/// First surcharge threshold for the payee's kind (Part II, "Surcharge on income-tax"; for tax
/// collected, Finance Act 2023 s.2(8), Finance (No. 2) Act 2024 s.2(8), Finance Act 2025 s.2(8) and
/// Finance Act 2026 s.3(9), read 2026-12-18 at wm.incometaxindia.gov.in/w/section-2-132, -134,
/// -135 and /web/guest/w/section-3-257): Rs 50 lakh, or Rs 1 crore for a firm or a company.
fn first_threshold(deductee: DeducteeType) -> Paise {
    match deductee {
        DeducteeType::IndividualHuf | DeducteeType::Other => Paise::new(5_000_000 * 100),
        DeducteeType::Firm | DeducteeType::Company => Paise::new(10_000_000 * 100),
    }
}

/// The surcharge rate on tax deducted from, or collected from, a payee outside India, from the
/// year's total of sums paid or likely to be paid and subject to the deduction or collection:
/// `answers` are whether they stay within the first threshold and, if not, the band. Shared by
/// [`deduct_non_resident`] and the TCS working of a buyer outside India. `who` names where the
/// party's answers are kept, and `by_hand` how the
/// voucher is saved without this working, for the refusals.
pub(crate) fn surcharge_rate(
    provision: &str,
    (who, by_hand): (&str, &str),
    (deductee, year_total): (DeducteeType, Paise),
    (within, band): (Option<bool>, Option<SurchargeBand>),
) -> Outcome<Rate> {
    match within {
        None => Outcome::unsupported(
            format!("{provision}: surcharge"),
            format!(
                "Surcharge turns on the sums paid or likely to be paid to the payee in the year. \
                 Answer in {who} whether they stay within the first surcharge threshold."
            ),
        ),
        Some(false) => {
            surcharge_past_threshold(provision, (who, by_hand), (deductee, year_total), band)
        }
        Some(true) if year_total > first_threshold(deductee) => Outcome::unsupported(
            format!("{provision}: surcharge past the first threshold"),
            format!(
                "The books already show more than the first surcharge threshold paid to this \
                 payee this year; answer the band past it in {who}."
            ),
        ),
        Some(true) => Outcome::Value(Rate(Decimal::from(0))),
    }
}

/// The surcharge rate when the year's sums to the payee are past its first threshold, from the
/// band the party answered (Part II, "Surcharge on income-tax", of the Finance Act 2023, the
/// Finance (No. 2) Act 2024, the Finance Act 2025 and the Finance Act 2026, the same in all four;
/// read 2026-12-08 at wm.incometaxindia.gov.in/w/first-schedule-102, -101, -100 and -104):
///
/// - an individual, HUF, AOP, BOI or artificial juridical person: 10% over Rs 50 lakh up to
///   Rs 1 crore, 15% over Rs 1 crore up to Rs 2 crore (dividends and capital gains included in
///   both); past Rs 2 crore the rate turns on the dividend and capital gains part and on
///   s.115BAC(1A) (2026: s.202): refused;
/// - a firm: 12% over Rs 1 crore;
/// - a company other than a domestic company: 2% over Rs 1 crore up to Rs 10 crore, 5% past it;
/// - any other payee (a co-operative society, or an AOP of companies only, whose bands differ):
///   refused.
///
/// A band below the payee's first threshold contradicts the answer that the sums are past it, and
/// the books' own year total past the band's top contradicts the band: both refused.
fn surcharge_past_threshold(
    provision: &str,
    (who, by_hand): (&str, &str),
    (deductee, year_total): (DeducteeType, Paise),
    band: Option<SurchargeBand>,
) -> Outcome<Rate> {
    let Some(band) = band else {
        return Outcome::unsupported(
            format!("{provision}: surcharge band"),
            format!(
                "The sums to the payee are past the first surcharge threshold. Answer in {who} \
                 which band the year's sums paid or likely to be paid fall in."
            ),
        );
    };
    let crore = |n: i64| Paise::new(n * 10_000_000 * 100);
    let top = match band {
        SurchargeBand::Over50LakhTo1Crore => Some(crore(1)),
        SurchargeBand::Over1CroreTo2Crore => Some(crore(2)),
        SurchargeBand::Over2CroreTo10Crore => Some(crore(10)),
        SurchargeBand::Over10Crore => None,
    };
    if let Some(top) = top
        && year_total > top
    {
        return Outcome::unsupported(
            format!("{provision}: surcharge band"),
            format!(
                "The books already show more paid to this payee this year than the top of the \
                 band answered; correct the band in {who}."
            ),
        );
    }
    let percent = match (deductee, band) {
        (DeducteeType::IndividualHuf, SurchargeBand::Over50LakhTo1Crore) => 10,
        (DeducteeType::IndividualHuf, SurchargeBand::Over1CroreTo2Crore) => 15,
        (
            DeducteeType::IndividualHuf,
            SurchargeBand::Over2CroreTo10Crore | SurchargeBand::Over10Crore,
        ) => {
            return Outcome::unsupported(
                format!("{provision}: surcharge past 2 crore rupees"),
                format!(
                    "Past 2 crore rupees an individual's surcharge turns on the dividend and \
                     capital gains part of the sums and on whether the new tax regime applies. \
                     {by_hand}"
                ),
            );
        }
        (DeducteeType::Firm | DeducteeType::Company, SurchargeBand::Over50LakhTo1Crore) => {
            return Outcome::unsupported(
                format!("{provision}: surcharge band"),
                "A firm or a company pays no surcharge up to 1 crore rupees, its first threshold; \
                 answer that the year's sums stay within the first threshold, or correct the band.",
            );
        }
        (
            DeducteeType::Firm,
            SurchargeBand::Over1CroreTo2Crore
            | SurchargeBand::Over2CroreTo10Crore
            | SurchargeBand::Over10Crore,
        ) => 12,
        (
            DeducteeType::Company,
            SurchargeBand::Over1CroreTo2Crore | SurchargeBand::Over2CroreTo10Crore,
        ) => 2,
        (DeducteeType::Company, SurchargeBand::Over10Crore) => 5,
        (DeducteeType::Other, _) => {
            return Outcome::unsupported(
                format!("{provision}: surcharge past the first threshold"),
                format!(
                    "Another kind of payee may be a co-operative society or an association of \
                     companies only, whose surcharge bands differ. {by_hand}"
                ),
            );
        }
    };
    Outcome::Value(Rate(Decimal::from(percent)))
}
