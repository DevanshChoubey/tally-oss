//! The final working of common credit for a real-estate project, on its completion or first
//! occupation: CGST Rules 42(3) to (6) for inputs and input services, and 43(2) to (5) for
//! capital goods.
//!
//! # Sources (read 2026-12-21)
//!
//! * CBIC's consolidated CGST Rules, Part A, as amended to 1 January 2022, pp. 38-48:
//!   cbic-gst.gov.in/pdf/01012022-CGST-Rules-2017-amended_Part-A.pdf.
//! * Notification 16/2019-Central Tax of 29 March 2019, paras 3 and 4, which put the sub-rules in
//!   from 1 April 2019:
//!   gstcouncil.gov.in/sites/default/files/2024-05/notfctn-16-central-tax-english-2019.pdf.
//!
//! The page of the rules in force today (taxinformation.cbic.gov.in) did not open on that day; the
//! extracts of it that a web search quoted have the same words.
//!
//! # The law
//!
//! * **Rule 42(3)**: for services of para 5(b) of Schedule II, for each ongoing project, or
//!   project begun on or after 1 April 2019, that did not undergo or require a transition of
//!   credit on the change of rates of 1 April 2019, the credit is calculated finally for the
//!   whole period from the later of commencement and 1 July 2017 to the earlier of completion and
//!   first occupation, as sub-rule (1) has it, but with E = carpet area of the apartments whose
//!   construction is exempt + carpet area of those not exempt and not booked by the completion
//!   certificate or first occupation, whichever is earlier, and F = carpet area of all the
//!   apartments. (a) final D1 + D2 above the total of the periods': the excess is reversed in
//!   GSTR-3B or DRC-03 not later than the September after the financial year of completion or
//!   first occupation, with s.50(1) interest from 1 April after that year to the payment;
//!   (b) below it: the excess is claimed as credit not later than that September.
//! * **Rule 42(4)**: the commercial portion of a project other than a residential real estate
//!   project (RREP) that did undergo the transition: `C3aggregate_comm` = (C3 of the periods from
//!   1 July 2017 to 31 March 2019) x AC / AT + (C3 of the periods from 1 April 2019 to completion
//!   or first occupation); `C3final_comm` = `C3aggregate_comm` x E / F, F = AC. An excess of the
//!   aggregate over the final is reversed (c), of the final over the aggregate claimed (d), with
//!   the same dates and interest.
//! * **Rule 42(5)**: no final calculation for an RREP that underwent the transition.
//! * **Rules 42(6) and 43(4)**: credit on what is used for more than one project "shall be
//!   assigned to each project on a reasonable basis".
//! * **Rule 43(2)**: `Tefinal` = (E1 + E2 + E3) / F x `Tcfinal`; E1 = carpet area of exempt
//!   apartments; E2 = carpet area of the apartments partly exempt and partly taxable because of
//!   the change of rates x V1 / (V1 + V2), the exempt and taxable values of their supply; E3 =
//!   carpet area of those not exempt and not booked by completion or first occupation. `Tcfinal`
//!   is the total of `Afinal` = A x months of use for the project / 60, part of a month being a
//!   complete month (Explanation). `Tefinal` against the total of the periods' Te is reversed or
//!   claimed as under Rule 42(3).
//! * **Rule 43(3)**: worked out separately for each tax.
//! * **Rule 43(5)**: credit for the useful life left at completion is availed in the project in
//!   which the capital goods are further used.
//!
//! * **T4 is nil** in the construction phase (Explanation to Rule 42(1)(f)): inputs are commonly
//!   used for apartments booked before completion and those that are not. The period of Rule 42(3)
//!   ends with that phase, so C2 = C1 here and no T4 is asked for.
//!
//! Apartments taxed at the rates of items (i), (ia), (ib), (ic) and (id) of serial 3 of
//! Notification 11/2017-CT (Rate), those without credit, are counted in E (Explanation 2 to the
//! first proviso of Rule 42(1)(i), and the same in Rule 43(1)(g)); the caller puts their area
//! there. "Carpet area" is that of the Real Estate (Regulation and Development) Act 2016 s.2(k).
//! An apartment is booked by a day only if, by then, part of the supply of its construction has
//! its time of supply, at least one instalment is credited to the bank account, and an allotment
//! letter, sale agreement or like document is issued (Explanation 2(xi) to Rule 43).
//!
//! # Rule 42(4)(b) is worked out as it is written
//!
//! Its E is the commercial area that has **not** been booked. The final *eligible* credit is so
//! the larger the more is unsold, and a project sold out before completion keeps none, the
//! opposite of Rule 42(3). It reads like a slip of drafting, but no correction was found.
//! [`CommercialFinalCredit`] says `as_written` in the names of the figures that rest on it, and a
//! caller must show that beside them.
//!
//! # What is not decided
//!
//! * **Rounding**: the rules give none; a figure that is not a whole number of paise is
//!   `Unsupported`, as in [`crate::itc_conditions`].
//! * **Interest** on a reversal: no day count or rounding, so only the day it starts is given.
//! * **The last return**, when the completion certificate and the first occupation fall in
//!   different financial years: the rule names both years and not which governs.
//! * **Completion before 1 April 2019**, when these sub-rules were not in force.
//! * **The "reasonable basis"** between projects: the engine picks none, and only checks an
//!   assignment made by the user ([`check_project_assignment`]).

use ledgerly_core::{Date, Decimal, MoneyError, Outcome, Paise, Period};
use time::Month;
use time::macros::date;

use crate::GstError;
use crate::gstr3b::Gstr3bTaxAmounts;
use crate::itc_conditions::{ReturnCycle, split_difference, tax_period_containing};

/// Returns the value of an `Outcome`, or leaves the function with the `Unsupported`.
macro_rules! supported {
    ($e:expr) => {
        match $e {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
    };
}

/// The earliest day the period of a project's final working begins.
const GST_FROM: Date = date!(2017 - 07 - 01);

/// The day the sub-rules came into force and the rates changed.
const RATES_CHANGED: Date = date!(2019 - 04 - 01);

/// The months of useful life in `Afinal`.
const LIFE_MONTHS: u32 = 60;

/// Decimal places of a carpet area that are read.
const AREA_PLACES: u32 = 6;

const WHAT_42_3: &str = "the Rule 42(3) final working of a project's common credit";
const WHAT_42_4: &str = "the Rule 42(4) final working of a project's commercial portion";
const WHAT_43_2: &str = "the Rule 43(2) final working of a project's capital goods credit";

/// The facts of a project that say which sub-rule governs it, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectFacts {
    /// The day the project commenced.
    pub commencement: Date,
    /// The day the completion certificate was issued, if it was.
    pub completion_certificate: Option<Date>,
    /// The day of the first occupation, if there was one.
    pub first_occupation: Option<Date>,
    /// The project is a residential real estate project (RREP): the commercial apartments are not
    /// more than 15 per cent of its carpet area (Explanation 2(iv) to Rule 43).
    pub residential_rrep: bool,
    /// The project underwent a transition of input tax credit on the change of rates of
    /// 1 April 2019 (it moved to the rates without credit).
    pub credit_transition: bool,
    /// How often GSTR-3B is furnished, for the last return that can carry the result.
    pub cycle: ReturnCycle,
}

/// Which sub-rule of Rule 42 makes the final calculation for a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinalWorking {
    /// Rule 42(3): the whole project, [`rule42_project_final`].
    WholeProject,
    /// Rule 42(4): the commercial portion only, [`rule42_commercial_final`].
    CommercialPortion,
    /// Rule 42(5): none is required.
    NotRequired,
}

/// When the result of a final working is entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FinalDue {
    /// The last tax period whose GSTR-3B can carry the reversal or the claim: the one holding
    /// the September after the financial year of completion or first occupation.
    pub last_return_period: Period,
    /// The day interest on a reversal starts (1 April after that year). It bears on
    /// [`FinalDifference::to_reverse`] only.
    pub interest_from: Date,
}

/// The final figure against what was done in the tax periods, each tax head on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalDifference {
    /// To reverse, in GSTR-3B or DRC-03.
    pub to_reverse: Gstr3bTaxAmounts,
    /// To claim as credit in a return.
    pub to_claim: Gstr3bTaxAmounts,
    /// When; `Unsupported` where completion and first occupation are in different years.
    pub due: Outcome<FinalDue>,
    /// Interest on the reversal: nil when there is none, otherwise `Unsupported`.
    pub interest: Outcome<Gstr3bTaxAmounts>,
}

/// Inputs to Rule 42(3): the credit of the whole period of the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectCreditInputs {
    /// The project.
    pub project: ProjectFacts,
    /// T for the whole period, on inputs and input services of the project.
    pub total: Gstr3bTaxAmounts,
    /// T1, for non-business purposes only.
    pub non_business: Gstr3bTaxAmounts,
    /// T2, for exempt supplies only.
    pub exempt_only: Gstr3bTaxAmounts,
    /// T3, blocked by s.17(5).
    pub blocked: Gstr3bTaxAmounts,
    /// Common credit is partly for non-business purposes (D2 is then five per cent of C2).
    pub common_partly_non_business: bool,
    /// Carpet area of the apartments whose construction is exempt from tax.
    pub exempt_area: Decimal,
    /// Carpet area of those not exempt and not booked by completion or first occupation.
    pub unbooked_taxable_area: Decimal,
    /// F, carpet area of all the apartments, in the same unit.
    pub total_area: Decimal,
    /// The total of D1 and D2 worked out for the tax periods under Rule 42(1).
    pub periods_reversal: Gstr3bTaxAmounts,
}

/// The result of Rule 42(3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFinalCredit {
    /// The period of the calculation.
    pub period: Period,
    /// The common credit C2 = C1 = T - (T1 + T2 + T3), T4 being nil.
    pub c2: Gstr3bTaxAmounts,
    /// Final D1 = E / F x C2.
    pub d1: Gstr3bTaxAmounts,
    /// Final D2.
    pub d2: Gstr3bTaxAmounts,
    /// Final C3 = C2 - (D1 + D2).
    pub c3: Gstr3bTaxAmounts,
    /// Final D1 + D2 against the periods'.
    pub difference: FinalDifference,
}

/// Inputs to Rule 42(4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommercialCreditInputs {
    /// The project.
    pub project: ProjectFacts,
    /// Total of C3 for the tax periods from 1 July 2017 to 31 March 2019.
    pub c3_before_april_2019: Gstr3bTaxAmounts,
    /// Total of C3 for the tax periods from 1 April 2019 to completion or first occupation.
    pub c3_from_april_2019: Gstr3bTaxAmounts,
    /// AC, carpet area of the commercial apartments.
    pub commercial_area: Decimal,
    /// AT, carpet area of all the apartments.
    pub total_area: Decimal,
    /// E, carpet area of the commercial apartments not booked by completion or first occupation.
    pub unbooked_commercial_area: Decimal,
}

/// The result of Rule 42(4). See the module's note: clause (b) gives the final credit on the area
/// **not** booked, and is followed as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommercialFinalCredit {
    /// The period of the calculation.
    pub period: Period,
    /// `C3aggregate_comm`.
    pub c3_aggregate: Gstr3bTaxAmounts,
    /// `C3final_comm`, by the words of clause (b).
    pub c3_final_as_written: Gstr3bTaxAmounts,
    /// The aggregate against the final, by the words of clauses (b) to (d).
    pub difference_as_written: FinalDifference,
}

/// Capital goods used for the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectCapitalGoods {
    /// A, the credit on them (the project's part, where they are used for several at once).
    pub credit: Gstr3bTaxAmounts,
    /// Months of their useful life used up for other projects before this one.
    pub earlier_months: u32,
    /// Complete months of use for this project.
    pub complete_months: u32,
    /// There is a part of a month beside those, which counts as a complete month.
    pub part_month: bool,
}

/// Apartments whose supply is partly exempt and partly taxable because of the change of rates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartlyExemptApartments {
    /// Their carpet area.
    pub area: Decimal,
    /// V1, the value of their supply that was exempt.
    pub exempt_value: Paise,
    /// V2, the value of their supply that was taxable.
    pub taxable_value: Paise,
}

/// Inputs to Rule 43(2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectCapitalInputs {
    /// The project.
    pub project: ProjectFacts,
    /// Every capital goods used in the project.
    pub goods: Vec<ProjectCapitalGoods>,
    /// E1, carpet area of the apartments whose construction is exempt.
    pub exempt_area: Decimal,
    /// What E2 is worked out from, when there are such apartments.
    pub partly_exempt: Option<PartlyExemptApartments>,
    /// E3, carpet area of those not exempt and not booked by completion or first occupation.
    pub unbooked_taxable_area: Decimal,
    /// F, carpet area of all the apartments, in the same unit.
    pub total_area: Decimal,
    /// The total of Te determined for the tax periods under Rule 43(1).
    pub periods_te: Gstr3bTaxAmounts,
}

/// `Afinal` of one capital goods and what is left of its life.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapitalGoodsFinal {
    /// Months counted for the project.
    pub months: u32,
    /// `Afinal` = A x months / 60.
    pub a_final: Outcome<Gstr3bTaxAmounts>,
    /// Rule 43(5): months of life left on completion.
    pub remaining_months: u32,
    /// Rule 43(5): the credit for them, availed in the project of further use.
    pub remaining_credit: Outcome<Gstr3bTaxAmounts>,
}

/// The result of Rule 43(2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectCapitalFinal {
    /// The period of the calculation.
    pub period: Period,
    /// Each capital goods, in the order given.
    pub goods: Vec<CapitalGoodsFinal>,
    /// `Tcfinal`; `Unsupported` when it is not a whole number of paise.
    pub tc_final: Outcome<Gstr3bTaxAmounts>,
    /// `Tefinal`.
    pub te_final: Gstr3bTaxAmounts,
    /// `Tefinal` against the periods' Te.
    pub difference: FinalDifference,
}

/// The sub-rule of Rule 42 that makes a project's final calculation.
///
/// # Errors
/// [`GstError::Invalid`] for a transition of credit in a project begun on or after 1 April 2019.
pub fn rule42_final_working(p: &ProjectFacts) -> Result<FinalWorking, GstError> {
    if !p.credit_transition {
        return Ok(FinalWorking::WholeProject);
    }
    if p.commencement >= RATES_CHANGED {
        return Err(invalid(
            "credit transition",
            "a project begun on or after 1 April 2019 had no credit to move over on that day",
        ));
    }
    Ok(if p.residential_rrep {
        FinalWorking::NotRequired
    } else {
        FinalWorking::CommercialPortion
    })
}

/// Rule 42(3): the final D1 and D2 of a project on carpet area, against those of the periods.
///
/// `Unsupported` for a project not complete or occupied, one that was so before 1 April 2019, one
/// governed by Rule 42(4) or (5), and a share that is not a whole number of paise.
///
/// # Errors
/// [`GstError::Invalid`] for negative or inconsistent figures, [`GstError::Money`] on overflow.
pub fn rule42_project_final(
    i: &ProjectCreditInputs,
) -> Result<Outcome<ProjectFinalCredit>, GstError> {
    for (field, amounts) in [
        ("T", i.total),
        ("T1", i.non_business),
        ("T2", i.exempt_only),
        ("T3", i.blocked),
        ("the periods' D1 and D2", i.periods_reversal),
    ] {
        not_negative(field, amounts)?;
    }
    let e = add_units(units(i.exempt_area)?, units(i.unbooked_taxable_area)?)?;
    let f = units(i.total_area)?;
    part_of_whole(e, f)?;
    match rule42_final_working(&i.project)? {
        FinalWorking::WholeProject => {}
        FinalWorking::CommercialPortion => {
            return Ok(Outcome::unsupported(
                WHAT_42_3,
                "the project underwent the credit transition of 1 April 2019; Rule 42(4) governs \
                 its commercial portion instead",
            ));
        }
        FinalWorking::NotRequired => return Ok(not_required(WHAT_42_3)),
    }
    let period = supported!(project_period(&i.project, WHAT_42_3)?);

    let excluded = combine(
        combine(i.non_business, i.exempt_only, plus)?,
        i.blocked,
        plus,
    )?;
    // T4 is nil in the construction phase, so C2 = C1.
    let c2 = combine(i.total, excluded, minus)?;
    if any_negative(c2) {
        return Err(invalid(
            "Rule 42 amounts",
            "T1 + T2 + T3 are parts of T and cannot exceed it",
        ));
    }
    let d1 = supported!(portion(c2, e, f, WHAT_42_3)?);
    let d2 = if i.common_partly_non_business {
        supported!(portion(c2, 5, 100, WHAT_42_3)?)
    } else {
        Gstr3bTaxAmounts::default()
    };
    let reversal = combine(d1, d2, plus)?;
    // With E / F above 95 per cent and D2, sub-rule (1) would leave C3 below nil.
    if any_negative(combine(c2, reversal, minus)?) {
        return Ok(Outcome::unsupported(
            WHAT_42_3,
            "D1 and D2 together come to more than the common credit C2, and the rule does not say \
             what is then reversed",
        ));
    }
    let c3 = combine(c2, reversal, minus)?;
    let difference = difference(reversal, i.periods_reversal, &i.project, WHAT_42_3)?;
    Ok(Outcome::Value(ProjectFinalCredit {
        period,
        c2,
        d1,
        d2,
        c3,
        difference,
    }))
}

/// Rule 42(4): the final credit on the commercial portion of a project, other than an RREP, that
/// underwent the credit transition of 1 April 2019. Clause (b) is followed as written (module
/// note).
///
/// `Unsupported` for a project not complete or occupied, one that was so before 1 April 2019, one
/// governed by Rule 42(3) or (5), and a share that is not a whole number of paise.
///
/// # Errors
/// [`GstError::Invalid`] for negative or inconsistent figures, [`GstError::Money`] on overflow.
pub fn rule42_commercial_final(
    i: &CommercialCreditInputs,
) -> Result<Outcome<CommercialFinalCredit>, GstError> {
    not_negative("C3 before 1 April 2019", i.c3_before_april_2019)?;
    not_negative("C3 from 1 April 2019", i.c3_from_april_2019)?;
    let commercial = units(i.commercial_area)?;
    let all = units(i.total_area)?;
    let unbooked = units(i.unbooked_commercial_area)?;
    part_of_whole(commercial, all)?;
    match rule42_final_working(&i.project)? {
        FinalWorking::CommercialPortion => {}
        FinalWorking::WholeProject => {
            return Ok(Outcome::unsupported(
                WHAT_42_4,
                "the project underwent no credit transition on 1 April 2019; Rule 42(3) governs \
                 the whole of it instead",
            ));
        }
        FinalWorking::NotRequired => return Ok(not_required(WHAT_42_4)),
    }
    // Explanation 2(iv) to Rule 43: commercial area of not more than 15 per cent makes an RREP.
    let is_rrep = commercial.checked_mul(100).ok_or(MoneyError::Overflow)?
        <= all.checked_mul(15).ok_or(MoneyError::Overflow)?;
    if is_rrep {
        return Err(invalid(
            "commercial area",
            "a project whose commercial apartments are not more than 15 per cent of its carpet \
             area is a residential real estate project, and Rule 42(5) governs it",
        ));
    }
    part_of_whole(unbooked, commercial)?;
    let period = supported!(project_period(&i.project, WHAT_42_4)?);

    let before = supported!(portion(i.c3_before_april_2019, commercial, all, WHAT_42_4)?);
    let c3_aggregate = combine(before, i.c3_from_april_2019, plus)?;
    let c3_final_as_written = supported!(portion(c3_aggregate, unbooked, commercial, WHAT_42_4)?);
    // (c): the aggregate above the final is reversed; (d): below it, claimed.
    let difference_as_written =
        difference(c3_aggregate, c3_final_as_written, &i.project, WHAT_42_4)?;
    Ok(Outcome::Value(CommercialFinalCredit {
        period,
        c3_aggregate,
        c3_final_as_written,
        difference_as_written,
    }))
}

/// Rule 43(2), with (3) and (5): the final Te of a project's capital goods, against that of the
/// periods, and the credit for the life the goods have left.
///
/// `Tefinal` is worked out from the exact `Tcfinal`, so a `Tcfinal` that is not whole paise does
/// not by itself stop it.
///
/// `Unsupported` for a project not complete or occupied, one that was so before 1 April 2019,
/// goods used past sixty months, and a `Tefinal` that is not a whole number of paise.
///
/// # Errors
/// [`GstError::Invalid`] for negative or inconsistent figures, [`GstError::Money`] on overflow.
pub fn rule43_project_final(
    i: &ProjectCapitalInputs,
) -> Result<Outcome<ProjectCapitalFinal>, GstError> {
    not_negative("the periods' Te", i.periods_te)?;
    let (e, f) = capital_share(i)?;
    // The transition is an input here through E2; this only refuses an impossible one.
    rule42_final_working(&i.project)?;
    let period = supported!(project_period(&i.project, WHAT_43_2)?);
    let longest = months_touched(period);

    let mut goods = Vec::with_capacity(i.goods.len());
    // The total of A x months: Tcfinal is this over sixty.
    let mut credit_months = Gstr3bTaxAmounts::default();
    for g in &i.goods {
        not_negative("credit on capital goods", g.credit)?;
        let months = g
            .complete_months
            .checked_add(u32::from(g.part_month))
            .ok_or(MoneyError::Overflow)?;
        if months > longest {
            return Err(invalid(
                "months of use",
                "capital goods cannot be used for longer than the project's period",
            ));
        }
        let left = g
            .earlier_months
            .checked_add(months)
            .and_then(|used| LIFE_MONTHS.checked_sub(used));
        let Some(remaining_months) = left else {
            return Ok(Outcome::unsupported(
                WHAT_43_2,
                "capital goods are used for more than sixty months in all, and the rule does not \
                 say how their credit is then counted",
            ));
        };
        credit_months = combine(credit_months, times(g.credit, months)?, plus)?;
        goods.push(CapitalGoodsFinal {
            months,
            a_final: portion(g.credit, months.into(), LIFE_MONTHS.into(), WHAT_43_2)?,
            remaining_months,
            remaining_credit: portion(
                g.credit,
                remaining_months.into(),
                LIFE_MONTHS.into(),
                "the Rule 43(5) credit for the remaining life of capital goods",
            )?,
        });
    }
    let common_final = portion(credit_months, 1, LIFE_MONTHS.into(), WHAT_43_2)?;
    let sixty_f = f
        .checked_mul(LIFE_MONTHS.into())
        .ok_or(MoneyError::Overflow)?;
    let te_final = supported!(portion(credit_months, e, sixty_f, WHAT_43_2)?);
    let difference = difference(te_final, i.periods_te, &i.project, WHAT_43_2)?;
    Ok(Outcome::Value(ProjectCapitalFinal {
        period,
        goods,
        tc_final: common_final,
        te_final,
        difference,
    }))
}

/// Rules 42(6) and 43(4): checks that a credit used for several projects is assigned to them in
/// full and no more, head by head. The "reasonable basis" is the user's; the rule names none.
///
/// # Errors
/// [`GstError::Invalid`] for a negative part or parts that do not add up to the credit,
/// [`GstError::Money`] on overflow.
pub fn check_project_assignment(
    credit: Gstr3bTaxAmounts,
    parts: &[Gstr3bTaxAmounts],
) -> Result<(), GstError> {
    not_negative("credit", credit)?;
    let mut sum = Gstr3bTaxAmounts::default();
    for part in parts {
        not_negative("credit assigned to a project", *part)?;
        sum = combine(sum, *part, plus)?;
    }
    if sum == credit {
        Ok(())
    } else {
        Err(invalid(
            "credit assigned to projects",
            "the projects' parts must add up to the credit in each tax head",
        ))
    }
}

/// E1 + E2 + E3 and F of Rule 43(2) as whole numbers in the same proportion.
fn capital_share(i: &ProjectCapitalInputs) -> Result<(i128, i128), GstError> {
    let e1_e3 = add_units(units(i.exempt_area)?, units(i.unbooked_taxable_area)?)?;
    let f = units(i.total_area)?;
    let Some(mixed) = i.partly_exempt else {
        part_of_whole(e1_e3, f)?;
        return Ok((e1_e3, f));
    };
    let area = units(mixed.area)?;
    part_of_whole(add_units(e1_e3, area)?, f)?;
    if mixed.exempt_value.is_negative() || mixed.taxable_value.is_negative() {
        return Err(invalid("V1 and V2", "a value of supply cannot be negative"));
    }
    let v1 = i128::from(mixed.exempt_value.get());
    let v = add_units(v1, i128::from(mixed.taxable_value.get()))?;
    if v == 0 {
        return Err(invalid(
            "V1 and V2",
            "apartments partly exempt and partly taxable must have a value of supply",
        ));
    }
    // (E1 + E3 + area x V1 / V) / F = ((E1 + E3) x V + area x V1) / (F x V)
    let whole = e1_e3.checked_mul(v);
    let mixed_part = area.checked_mul(v1);
    let e = whole
        .zip(mixed_part)
        .and_then(|(a, b)| a.checked_add(b))
        .ok_or(MoneyError::Overflow)?;
    let f = f.checked_mul(v).ok_or(MoneyError::Overflow)?;
    Ok((e, f))
}

/// The day the project was complete or first occupied, whichever is earlier.
fn completion(p: &ProjectFacts) -> Option<Date> {
    match (p.completion_certificate, p.first_occupation) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// From the later of commencement and 1 July 2017 to completion or first occupation.
fn project_period(p: &ProjectFacts, what: &str) -> Result<Outcome<Period>, GstError> {
    let Some(end) = completion(p) else {
        return Ok(Outcome::unsupported(
            what,
            "the project has neither a completion certificate nor a first occupation, and the \
             final working is made only then",
        ));
    };
    if end < p.commencement {
        return Err(invalid(
            "completion",
            "a project cannot be complete or occupied before it commences",
        ));
    }
    if end < RATES_CHANGED {
        return Ok(Outcome::unsupported(
            what,
            "the project was complete or occupied before 1 April 2019, when the final working on \
             carpet area came into force (Notification 16/2019-CT)",
        ));
    }
    Ok(Outcome::Value(Period::new(
        p.commencement.max(GST_FROM),
        end,
    )?))
}

/// The year in which the financial year holding `day` ends.
fn year_end(day: Date) -> Option<i32> {
    if day.month() >= Month::April {
        day.year().checked_add(1)
    } else {
        Some(day.year())
    }
}

/// The last return that can carry the result, and the day interest starts.
fn due(p: &ProjectFacts, what: &str) -> Outcome<FinalDue> {
    if let (Some(a), Some(b)) = (p.completion_certificate, p.first_occupation)
        && year_end(a) != year_end(b)
    {
        return Outcome::unsupported(
            what,
            "the completion certificate and the first occupation are in different financial \
             years, and the rule does not say which year sets the last return and the start of \
             interest",
        );
    }
    completion(p)
        .and_then(year_end)
        .and_then(|year| {
            let september = Date::from_calendar_date(year, Month::September, 1).ok()?;
            Some(FinalDue {
                last_return_period: tax_period_containing(september, p.cycle)?,
                interest_from: Date::from_calendar_date(year, Month::April, 1).ok()?,
            })
        })
        .map_or_else(
            || Outcome::unsupported(what, "the date is outside the supported calendar"),
            Outcome::Value,
        )
}

/// `a` above `b` is reversed, below it claimed, each head on its own.
fn difference(
    a: Gstr3bTaxAmounts,
    b: Gstr3bTaxAmounts,
    p: &ProjectFacts,
    what: &str,
) -> Result<FinalDifference, GstError> {
    let (to_reverse, to_claim) = split_difference(a, b)?;
    let interest = if to_reverse == Gstr3bTaxAmounts::default() {
        Outcome::Value(Gstr3bTaxAmounts::default())
    } else {
        Outcome::unsupported(
            what,
            "interest runs at the section 50(1) rate from 1 April after the year of completion or \
             first occupation to the day of payment, but the rule gives no day count or \
             rounding, so the amount is not worked out",
        )
    };
    Ok(FinalDifference {
        to_reverse,
        to_claim,
        due: due(p, what),
        interest,
    })
}

fn not_required<T>(what: &str) -> Outcome<T> {
    Outcome::unsupported(
        what,
        "Rule 42(5) requires no final calculation for a residential real estate project that \
         underwent the credit transition of 1 April 2019",
    )
}

/// The calendar months a period touches: no use within it can count for more.
fn months_touched(p: Period) -> u32 {
    let index = |d: Date| {
        i64::from(d.year())
            .saturating_mul(12)
            .saturating_add(i64::from(u8::from(d.month())))
    };
    let months = index(p.to())
        .saturating_sub(index(p.from()))
        .saturating_add(1);
    u32::try_from(months).unwrap_or(0)
}

/// A carpet area in millionths of its unit.
fn units(area: Decimal) -> Result<i128, GstError> {
    let area = area.normalize();
    if area.is_sign_negative() && !area.is_zero() {
        return Err(invalid("carpet area", "a carpet area cannot be negative"));
    }
    let Some(missing) = AREA_PLACES.checked_sub(area.scale()) else {
        return Err(invalid(
            "carpet area",
            "a carpet area has at most six decimal places",
        ));
    };
    10_i128
        .checked_pow(missing)
        .and_then(|m| area.mantissa().checked_mul(m))
        .ok_or(GstError::Money(MoneyError::Overflow))
}

fn add_units(a: i128, b: i128) -> Result<i128, GstError> {
    a.checked_add(b)
        .ok_or(GstError::Money(MoneyError::Overflow))
}

fn part_of_whole(part: i128, whole: i128) -> Result<(), GstError> {
    if whole <= 0 {
        return Err(invalid(
            "carpet area",
            "the total carpet area must be above zero",
        ));
    }
    if part > whole {
        return Err(invalid(
            "carpet area",
            "the areas are parts of the total carpet area and cannot exceed it",
        ));
    }
    Ok(())
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Every head times `num / den` (`num` not negative, `den` above zero), when each is whole paise.
fn portion(
    amounts: Gstr3bTaxAmounts,
    num: i128,
    den: i128,
    what: &str,
) -> Result<Outcome<Gstr3bTaxAmounts>, GstError> {
    let common = gcd(num, den).max(1);
    let (num, den) = (num / common, den / common);
    if den <= 0 {
        return Err(invalid(
            "proportion",
            "the whole of a proportion must be above zero",
        ));
    }
    let mut out = [Paise::ZERO; 4];
    for (slot, head) in out.iter_mut().zip(heads(amounts)) {
        let product = i128::from(head.get())
            .checked_mul(num)
            .ok_or(MoneyError::Overflow)?;
        if product % den != 0 {
            return Ok(Outcome::unsupported(
                what,
                format!(
                    "{num}/{den} of {} paise is not a whole number of paise, and the rule does \
                     not say how the share is rounded",
                    head.get()
                ),
            ));
        }
        *slot = Paise::new(i64::try_from(product / den).map_err(|_| MoneyError::Overflow)?);
    }
    Ok(Outcome::Value(from_heads(out)))
}

fn heads(a: Gstr3bTaxAmounts) -> [Paise; 4] {
    [a.integrated, a.central, a.state_ut, a.cess]
}

fn from_heads([integrated, central, state_ut, cess]: [Paise; 4]) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated,
        central,
        state_ut,
        cess,
    }
}

fn plus(a: Paise, b: Paise) -> Result<Paise, MoneyError> {
    a.checked_add(b)
}

fn minus(a: Paise, b: Paise) -> Result<Paise, MoneyError> {
    a.checked_sub(b)
}

/// Head by head.
fn combine(
    a: Gstr3bTaxAmounts,
    b: Gstr3bTaxAmounts,
    op: fn(Paise, Paise) -> Result<Paise, MoneyError>,
) -> Result<Gstr3bTaxAmounts, GstError> {
    Ok(Gstr3bTaxAmounts {
        integrated: op(a.integrated, b.integrated)?,
        central: op(a.central, b.central)?,
        state_ut: op(a.state_ut, b.state_ut)?,
        cess: op(a.cess, b.cess)?,
    })
}

fn times(a: Gstr3bTaxAmounts, by: u32) -> Result<Gstr3bTaxAmounts, GstError> {
    let mut out = [Paise::ZERO; 4];
    for (slot, head) in out.iter_mut().zip(heads(a)) {
        *slot = Paise::new(
            head.get()
                .checked_mul(i64::from(by))
                .ok_or(MoneyError::Overflow)?,
        );
    }
    Ok(from_heads(out))
}

fn any_negative(a: Gstr3bTaxAmounts) -> bool {
    heads(a).iter().any(|p| p.is_negative())
}

fn not_negative(field: &str, a: Gstr3bTaxAmounts) -> Result<(), GstError> {
    if any_negative(a) {
        return Err(invalid(field, "an amount of credit cannot be negative"));
    }
    Ok(())
}

fn invalid(field: &str, reason: &str) -> GstError {
    GstError::Invalid {
        field: field.to_owned(),
        reason: reason.to_owned(),
    }
}
