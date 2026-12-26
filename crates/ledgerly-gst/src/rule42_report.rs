//! The working of Rule 42 of the CGST Rules for a tax period and for a financial year (round s95):
//! the reversal of input credit on inputs and input services used for both taxable and exempt
//! supplies, each step shown, so the user can check it.
//!
//! The arithmetic is [`crate::itc_conditions::rule42_common_credit`] and
//! [`crate::itc_conditions::rule42_annual_recomputation`]; this module gives them their inputs.
//!
//! # Sources (read 2026-12-20)
//!
//! * CGST Rules 2017 rule 42, read on taxinformation.cbic.gov.in on 2026-12-18 in round s68 (see
//!   [`crate::itc_conditions`]) and on the commentary page gst.taxbykk.com on 2026-12-20 (the
//!   official page did not open that day, its certificate could not be verified): T is the total input tax of the
//!   period, T1 credit for non-business use only, T2 credit for exempt supplies only, T3 credit
//!   blocked by s.17(5), T4 credit for taxable supplies only (zero-rated included); C1 = T -
//!   (T1 + T2 + T3), C2 = C1 - T4, D1 = E / F x C2, D2 = 5 per cent of C2 where the common
//!   credit is partly for non-business use, C3 = C2 - D1 - D2, each in each tax head. E is the
//!   aggregate value of exempt supplies and F the total turnover in the State, both in the tax
//!   period and both left out of tax; with no turnover E / F is that of the last period with
//!   turnover. Rule 42(2): the year is worked out again before the September return after it;
//!   more to reverse is reversed in that month's GSTR-3B or DRC-03 with interest from 1 April,
//!   less is claimed as credit in a return not later than that month's.
//! * CBIC Circular 170/02/2022-GST para 4.3 B (read from the GST Council's copy): the reversal
//!   under rule 42 is reported in table 4(B)(1).
//! * The accounting product's help "GSTR-3B report" (help.tallysolutions.com/gstr-3b-report/):
//!   it takes the reversal as a journal with the additional details "Exempt and non-business
//!   supplies - Rule 42(1)(m)" and "On account of claiming more - Rule 42 (2)(a)", and the claim
//!   as "Re-claim of reversal ITC - Rule 42 (2)(b)"; it has no mark on a purchase for what it is
//!   used for. So here the books give T, T3, E and F, and what each purchase is used for (T1,
//!   T2 and T4) is typed by the user and kept ([`Rule42Marks`]); the reversal itself is a
//!   journal ([`crate::itc_adjustment::AdjustmentReason::Rule42Monthly`] and the two others).
//!
//! # What the books give
//!
//! * T: credit in table 4(A)(3) and 4(A)(5), less the credit on capital goods the user entered
//!   (Rule 43 is not worked out here).
//! * T3: the credit in 4(B)(1) other than a Rule 42 journal: s.17(5) credit and credit marked
//!   ineligible. So blocked credit is out of C1 and is not reversed twice. Credit not available
//!   (table 4(D)(2)) is not in T; a Rule 37 reversal is of bills of earlier periods and is not
//!   taken off T.
//! * E: table 3.1(c), nil-rated and exempt supplies. F: tables 3.1(a), 3.1(b) and 3.1(c) together,
//!   and 3.1.1(ii), the services on which an e-commerce operator pays the tax under s.9(5) (round
//!   s111): they are the supplier's own taxable supplies, and s.2(112) counts "all taxable
//!   supplies" (CBIC Circular 167/23/2021-GST, Sl. 4, has the supplier "account such services in
//!   his aggregate turnover", "for threshold consideration or any other purpose in the Act";
//!   <https://cbic-gst.gov.in/pdf/Circular-167-17-12-2021-GST.pdf>, read 2026-12-25).
//!   Outward supplies outside GST (3.1(e)) make the working `Unsupported`: they are
//!   exempt supplies (CGST Act s.2(47)) and part of E and F (s.2(112)), less the excise duty and
//!   sales tax on them (Explanation to rule 42(1)(i)), which the books do not tell apart.
//!
//! # What is reversed
//!
//! Rule 42(1) lets only C1 = T - (T1 + T2 + T3) be credited. T3 is already in table 4(B)(1), so
//! what is still to be reversed is T1 + T2 + D1 + D2 (`Rule42Month::to_reverse`). In the year,
//! the Rule 42 journals are set first against the year's T1 + T2; only what is above that is
//! compared with the final D1 + D2 under rule 42(2). What is short of T1 + T2 is its own figure
//! (`Rule42Year::exclusive_left`) and is not part of the rule 42(2)(a) extra.
//!
//! # What is assumed, and said on the report
//!
//! Credit not marked as for one use only is common credit (C2), as the rule has it. The books do
//! not tell capital goods, sales of land, buildings or securities, or services of para 5(b) of
//! Schedule II apart; the notes say so.

use std::collections::BTreeMap;

use ledgerly_core::{Date, FinancialYear, Gstin, Outcome, Paise, Period, Unsupported};
use ledgerly_model::{Books, TypeOver};

use crate::GstError;
use crate::gstr3b::{
    Gstr3bTaxAmounts, Gstr3bWorking, add_amounts, build_gstr3b_with_facts, sub_amounts,
};
use crate::itc_adjustment::{AdjustmentReason, ItcAdjustment, adjustments, adjustments_in_period};
use crate::itc_conditions::{
    AnnualCommonCredit, AnnualCommonCreditInputs, CommonCredit, CommonCreditInputs, PeriodTurnover,
    ReturnCycle, rule42_annual_recomputation, rule42_common_credit, split_difference,
    tax_period_containing,
};
use crate::own_transfers::{books_for_return, untaxed_transfers};
use crate::pack::RulePack;
use crate::registration_type::change_reason;
use crate::return_facts::ReturnFacts;

/// Returns the value of an `Outcome`, or leaves the function with the `Unsupported`.
macro_rules! supported {
    ($e:expr) => {
        match $e {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
    };
}

/// The `what` of the working's refusals.
const WHAT: &str = "the Rule 42 reversal of input credit";

/// How many earlier tax periods are looked at for the last one with turnover.
const LOOK_BACK: usize = 24;

/// The number of figures a stored set of marks has: four heads for each of T1, T2, T4 and the
/// capital goods credit, and the non-business flag.
const STORED_FIGURES: usize = 17;

/// What the user knows about the use of the credit, which the books do not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rule42Marks {
    /// T1: credit on inputs and input services used only for non-business purposes.
    pub non_business: Gstr3bTaxAmounts,
    /// T2: credit on those used only for exempt supplies.
    pub exempt_only: Gstr3bTaxAmounts,
    /// T4: credit on those used only for taxable supplies, zero-rated ones included.
    pub taxable_only: Gstr3bTaxAmounts,
    /// Credit on capital goods in the period: Rule 43 governs it, so it is taken out of T.
    pub capital_goods: Gstr3bTaxAmounts,
    /// The common credit is partly used for non-business purposes (D2 is then five per cent of
    /// C2).
    pub partly_non_business: bool,
}

impl Rule42Marks {
    /// Whether the user marked any credit at all.
    #[must_use]
    pub fn any(&self) -> bool {
        let none = Gstr3bTaxAmounts::default();
        self.non_business != none
            || self.exempt_only != none
            || self.taxable_only != none
            || self.capital_goods != none
            || self.partly_non_business
    }

    /// The marks as the text kept in the company file: 17 whole numbers of paise (T1, T2, T4 and
    /// capital goods, each as integrated, central, state or UT and cess tax) and 1 or 0 for the
    /// non-business flag, separated by commas.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        for set in [
            self.non_business,
            self.exempt_only,
            self.taxable_only,
            self.capital_goods,
        ] {
            for head in [set.integrated, set.central, set.state_ut, set.cess] {
                parts.push(head.get().to_string());
            }
        }
        parts.push(u8::from(self.partly_non_business).to_string());
        parts.join(",")
    }

    /// The marks a stored text holds; `None` for text that is not 17 whole numbers, a negative
    /// amount, or a flag other than 0 or 1.
    #[must_use]
    pub fn from_text(text: &str) -> Option<Self> {
        let numbers: Vec<i64> = text
            .split(',')
            .map(|part| part.trim().parse::<i64>().ok())
            .collect::<Option<Vec<i64>>>()?;
        if numbers.len() != STORED_FIGURES || numbers.iter().any(|n| *n < 0) {
            return None;
        }
        let mut figures = numbers.into_iter();
        let mut take = || -> Option<Gstr3bTaxAmounts> {
            Some(Gstr3bTaxAmounts {
                integrated: Paise::new(figures.next()?),
                central: Paise::new(figures.next()?),
                state_ut: Paise::new(figures.next()?),
                cess: Paise::new(figures.next()?),
            })
        };
        let non_business = take()?;
        let exempt_only = take()?;
        let taxable_only = take()?;
        let capital_goods = take()?;
        let flag = figures.next()?;
        if flag > 1 {
            return None;
        }
        Some(Rule42Marks {
            non_business,
            exempt_only,
            taxable_only,
            capital_goods,
            partly_non_business: flag == 1,
        })
    }
}

/// Something the report says about how its figures were reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule42Note {
    /// No credit was marked: all credit but the blocked credit is taken as common credit, and
    /// credit on capital goods is not told apart.
    NothingMarked,
    /// Credit marked as for non-business use only (T1) or for exempt supplies only (T2) is out of
    /// C1 and is reversed in full, together with D1 and D2.
    ExclusiveCreditReversed,
    /// The period has no turnover: E and F are those of the last period with turnover, this one.
    EarlierTurnover(Period),
    /// The period has no exempt supply, so the share for exempt supplies is nil.
    NoExemptSupply,
    /// Nothing is to be reversed for the period.
    NothingToReverse,
    /// Sales of land, buildings and securities, and services of para 5(b) of Schedule II, are
    /// not told apart in the books: they are in E and F as ordinary sales.
    SpecialSuppliesNotSeparated,
    /// The year has not ended: the figures are so far, and nothing is to be entered for the year
    /// yet.
    YearNotOver,
    /// Tax periods before the registration takes effect or before the books begin are left out
    /// of the year (they are in `Rule42Year::left_out`).
    PeriodsLeftOut,
}

/// Rule 42(1) for one tax period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule42Month {
    /// The tax period.
    pub period: Period,
    /// What the user marked.
    pub marks: Rule42Marks,
    /// T, after the capital goods credit the user entered is taken out.
    pub total: Gstr3bTaxAmounts,
    /// T3, the blocked credit and credit marked ineligible, from table 4(B)(1).
    pub blocked: Gstr3bTaxAmounts,
    /// E of the period.
    pub exempt_turnover: Paise,
    /// F of the period.
    pub total_turnover: Paise,
    /// The steps C1, C2, D1, D2, C3 and the reversal D1 + D2, each tax head on its own.
    pub steps: CommonCredit,
    /// What is to be reversed: T1 + T2 + D1 + D2, per head.
    pub to_reverse: Gstr3bTaxAmounts,
    /// What Rule 42 journals dated in the period already reverse.
    pub entered: Gstr3bTaxAmounts,
    /// The reversal still to enter: `to_reverse` less `entered`, per head.
    pub still_to_enter: Gstr3bTaxAmounts,
    /// What is entered above the working, per head.
    pub entered_over: Gstr3bTaxAmounts,
    /// What the report says about its figures.
    pub notes: Vec<Rule42Note>,
}

/// What the books give for one tax period.
#[derive(Debug, Clone, Copy)]
struct Basis {
    total: Gstr3bTaxAmounts,
    blocked: Gstr3bTaxAmounts,
    exempt_turnover: Paise,
    total_turnover: Paise,
}

fn ids_text(ids: &[ledgerly_core::VoucherId]) -> String {
    ids.iter()
        .take(5)
        .map(|id| id.0.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// E and F of a working, or why they are not known.
fn turnover_of(w: &Gstr3bWorking) -> Result<Outcome<(Paise, Paise)>, GstError> {
    if !w.outward_non_gst_value.is_zero() {
        return Ok(Outcome::unsupported(
            WHAT,
            format!(
                "the books have outward supplies outside GST in {} (vouchers {}). They are exempt \
                 supplies and count in E and F (CGST Act s.2(47) and s.2(112)), but without the \
                 excise duty and the sales tax on them (Explanation to rule 42(1)(i)), and the \
                 books do not say how much of their value is such duty or tax, so the share is not \
                 worked out",
                w.period.from(),
                ids_text(&w.other_outward_vouchers)
            ),
        ));
    }
    let through_operator = match &w.ecommerce_pays {
        Outcome::Value(pays) => pays.taxable_value,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u.clone())),
    };
    let exempt = w.outward_nil_exempt_value;
    let total = w
        .outward_taxable_value
        .checked_add(through_operator)?
        .checked_add(w.zero_rated_value)?
        .checked_add(exempt)?;
    // E is part of F. Notes that take the taxable and zero-rated turnover below nil leave E above F,
    // and Rule 42(1)(i) gives no share for that.
    if exempt.is_negative() || total.is_negative() || exempt > total {
        return Ok(Outcome::unsupported(
            WHAT,
            format!(
                "the credit notes in {} are more than the sales they are on (taxable and zero-rated, or exempt), so E is not a part of F and Rule 42 gives no share",
                w.period.from()
            ),
        ));
    }
    Ok(Outcome::Value((exempt, total)))
}

/// T, T3, E and F of `period` from the GSTR-3B working.
fn basis_of(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    facts: &ReturnFacts,
    pack: &RulePack,
) -> Result<Outcome<Basis>, GstError> {
    let working = supported!(build_gstr3b_with_facts(
        books, gstin, period, pack, None, facts
    )?);
    let table = match &working.itc_table_4 {
        Outcome::Value(table) => table,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u.clone())),
    };
    let journals = supported!(adjustments_in_period(books, period)?);
    let (exempt_turnover, total_turnover) = supported!(turnover_of(&working)?);
    Ok(Outcome::Value(Basis {
        total: add_amounts(table.reverse_charge, table.all_other)?,
        blocked: sub_amounts(table.reversed_permanently, journals.reversed_rule_42)?,
        exempt_turnover,
        total_turnover,
    }))
}

fn has_negative(a: Gstr3bTaxAmounts) -> bool {
    [a.integrated, a.central, a.state_ut, a.cess]
        .iter()
        .any(|p| p.is_negative())
}

/// The credit Rule 42 apportions: T less the capital goods credit; `Unsupported` when what the
/// user marked is more than the credit in a head.
fn marked_inputs(
    basis: &Basis,
    marks: &Rule42Marks,
    period: Period,
) -> Result<Outcome<CommonCreditInputs>, GstError> {
    let total = sub_amounts(basis.total, marks.capital_goods)?;
    let used = add_amounts(
        add_amounts(marks.non_business, marks.exempt_only)?,
        add_amounts(basis.blocked, marks.taxable_only)?,
    )?;
    if has_negative(total) || has_negative(sub_amounts(total, used)?) {
        return Ok(Outcome::unsupported(
            WHAT,
            format!(
                "the credit you marked for {} is more than the credit in the books in a tax head: \
                 check the capital goods credit and the credit marked for one use",
                period.from()
            ),
        ));
    }
    Ok(Outcome::Value(CommonCreditInputs {
        total,
        non_business: marks.non_business,
        exempt: marks.exempt_only,
        blocked: basis.blocked,
        taxable_only: marks.taxable_only,
        exempt_turnover: basis.exempt_turnover,
        total_turnover: basis.total_turnover,
        common_partly_non_business: marks.partly_non_business,
        last_period_turnover: None,
    }))
}

/// The tax period before `period`.
fn previous_period(period: Period, cycle: ReturnCycle) -> Option<Period> {
    tax_period_containing(period.from().previous_day()?, cycle)
}

/// E and F of the last tax period before `period` with turnover, and that period.
fn last_with_turnover(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    (cycle, facts): (ReturnCycle, &ReturnFacts),
    pack: &RulePack,
) -> Result<Option<(Period, PeriodTurnover)>, GstError> {
    let mut at = period;
    for _ in 0..LOOK_BACK {
        let Some(before) = previous_period(at, cycle) else {
            return Ok(None);
        };
        at = before;
        match basis_of(books, gstin, before, facts, pack)? {
            Outcome::Value(basis) if !basis.total_turnover.is_zero() => {
                return Ok(Some((
                    before,
                    PeriodTurnover {
                        exempt_turnover: basis.exempt_turnover,
                        total_turnover: basis.total_turnover,
                    },
                )));
            }
            Outcome::Value(_) => {}
            Outcome::Unsupported(_) => return Ok(None),
        }
    }
    Ok(None)
}

/// The sum of what the journals with `reason` dated from `from` to `to` reverse or reclaim.
fn entered_sum(
    records: &[ItcAdjustment],
    reason: AdjustmentReason,
    from: Date,
    to: Date,
) -> Result<Gstr3bTaxAmounts, GstError> {
    let mut sum = Gstr3bTaxAmounts::default();
    for record in records {
        if record.reason == reason && from <= record.date && record.date <= to {
            sum = add_amounts(sum, record.amounts)?;
        }
    }
    Ok(sum)
}

fn month_notes(
    inputs: &CommonCreditInputs,
    marks: &Rule42Marks,
    earlier: Option<Period>,
    to_reverse: Gstr3bTaxAmounts,
) -> Vec<Rule42Note> {
    let none = Gstr3bTaxAmounts::default();
    let mut notes = Vec::new();
    if !marks.any() {
        notes.push(Rule42Note::NothingMarked);
    }
    if marks.non_business != none || marks.exempt_only != none {
        notes.push(Rule42Note::ExclusiveCreditReversed);
    }
    if let Some(period) = earlier {
        notes.push(Rule42Note::EarlierTurnover(period));
    }
    if inputs.exempt_turnover.is_zero() && earlier.is_none() {
        notes.push(Rule42Note::NoExemptSupply);
    }
    if to_reverse == none {
        notes.push(Rule42Note::NothingToReverse);
    }
    notes.push(Rule42Note::SpecialSuppliesNotSeparated);
    notes
}

/// Rule 42(1) for the tax period `period` of `cycle`: each step, and what Rule 42 journals of
/// the period already reverse. `Unsupported` when no filing frequency is recorded, when
/// `period` is not one return period, when the books have outward supplies outside GST in it,
/// when what was marked is more than the credit, and when the period has no turnover and no
/// earlier period has.
///
/// # Errors
/// [`GstError::NotFound`] and [`GstError::Invalid`] as
/// [`crate::gstr3b::build_gstr3b_with_cycle`]; [`GstError::Money`] on overflow.
pub fn rule42_month(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    cycle: Option<ReturnCycle>,
    pack: &RulePack,
    marks: Rule42Marks,
) -> Result<Outcome<Rule42Month>, GstError> {
    let facts = ReturnFacts::with_cycle(cycle);
    rule42_month_with_facts(books, gstin, period, &facts, pack, marks)
}

/// As [`rule42_month`], with everything the company records about its returns.
///
/// # Errors
/// As [`rule42_month`].
pub fn rule42_month_with_facts(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    facts: &ReturnFacts,
    pack: &RulePack,
    marks: Rule42Marks,
) -> Result<Outcome<Rule42Month>, GstError> {
    // The turnover, the credit and the journals of this registration only: it is a distinct person
    // (CGST Act s.25(4); see `crate::registration`), and `marks` are its own.
    let all = books;
    let view = supported!(books_for_return(books, gstin, period, WHAT)?);
    let books = view.as_ref();
    let Some(cycle) = facts.cycle else {
        return Ok(no_cycle());
    };
    if tax_period_containing(period.from(), cycle) != Some(period) {
        return Ok(Outcome::unsupported(
            WHAT,
            "the period is not one return period; choose a month, or a quarter if you file quarterly",
        ));
    }
    let basis = supported!(basis_of(books, gstin, period, facts, pack)?);
    let mut inputs = supported!(marked_inputs(&basis, &marks, period)?);
    let mut earlier = None;
    if inputs.total_turnover.is_zero()
        && let Some((before, turnover)) =
            last_with_turnover(books, gstin, period, (cycle, facts), pack)?
    {
        // A transfer to another GSTIN is turnover that is in no return, so the last period with
        // turnover would be another one.
        let since = Period::new(before.from(), period.to()).map_err(|e| GstError::Invalid {
            field: "period".to_owned(),
            reason: e.to_string(),
        })?;
        if let Some(why) = untaxed_transfers(all, gstin, since)? {
            return Ok(Outcome::unsupported(WHAT, why));
        }
        inputs.last_period_turnover = Some(turnover);
        earlier = Some(before);
    }
    let steps = supported!(rule42_common_credit(&inputs)?);
    let records = supported!(adjustments(books)?);
    let entered = entered_sum(
        &records,
        AdjustmentReason::Rule42Monthly,
        period.from(),
        period.to(),
    )?;
    let to_reverse = add_amounts(
        add_amounts(marks.non_business, marks.exempt_only)?,
        steps.reversal,
    )?;
    let (still_to_enter, entered_over) = split_difference(to_reverse, entered)?;
    let notes = month_notes(&inputs, &marks, earlier, to_reverse);
    Ok(Outcome::Value(Rule42Month {
        period,
        marks,
        total: inputs.total,
        blocked: inputs.blocked,
        exempt_turnover: basis.exempt_turnover,
        total_turnover: basis.total_turnover,
        steps,
        to_reverse,
        entered,
        still_to_enter,
        entered_over,
        notes,
    }))
}

fn no_cycle<T>() -> Outcome<T> {
    Outcome::unsupported(
        WHAT,
        "no GST filing frequency is recorded for the company; record whether it files monthly or quarterly",
    )
}

/// One tax period's figures in the year's working.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule42YearRow {
    /// The tax period.
    pub period: Period,
    /// T of the period, after the capital goods credit.
    pub total: Gstr3bTaxAmounts,
    /// E of the period.
    pub exempt_turnover: Paise,
    /// F of the period.
    pub total_turnover: Paise,
    /// What Rule 42 journals dated in the period reverse.
    pub entered: Gstr3bTaxAmounts,
    /// T of the period, all tax heads added.
    pub total_sum: Paise,
    /// What the journals dated in the period reverse, all tax heads added.
    pub entered_sum: Paise,
}

/// The four tax heads added up, with an error on overflow.
fn heads_total(a: Gstr3bTaxAmounts) -> Result<Paise, GstError> {
    Ok(a.integrated
        .checked_add(a.central)?
        .checked_add(a.state_ut)?
        .checked_add(a.cess)?)
}

/// Rule 42(2) for a financial year.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule42Year {
    /// The financial year.
    pub financial_year: FinancialYear,
    /// One row per tax period of the year.
    pub rows: Vec<Rule42YearRow>,
    /// The year's T, T1 to T4, E and F: the periods added up.
    pub inputs: CommonCreditInputs,
    /// The year's credit worked out again, against what the months reversed.
    pub annual: AnnualCommonCredit,
    /// What Rule 42 journals dated in the year reverse (the months' reversals).
    pub reversed_in_months: Gstr3bTaxAmounts,
    /// T1 + T2 of the year: credit reversed in full, set against the journals first.
    pub exclusive_credit: Gstr3bTaxAmounts,
    /// T1 + T2 not yet reversed by the journals of the year, per head. It is not part of the
    /// rule 42(2)(a) extra.
    pub exclusive_left: Gstr3bTaxAmounts,
    /// Today is not after the end of the year: the figures are so far and nothing is to be
    /// entered for the year yet.
    pub in_progress: bool,
    /// Tax periods left out: before the registration takes effect or before the books begin.
    pub left_out: Vec<Period>,
    /// What journals dated from 1 April after the year to the end of the September return have
    /// reversed for more than the months did.
    pub entered_additional: Gstr3bTaxAmounts,
    /// What such journals have claimed again.
    pub entered_reclaim: Gstr3bTaxAmounts,
    /// The additional reversal still to enter, per head.
    pub additional_left: Gstr3bTaxAmounts,
    /// The claim still to enter, per head.
    pub reclaim_left: Gstr3bTaxAmounts,
    /// What is entered above the additional reversal, per head.
    pub additional_over: Gstr3bTaxAmounts,
    /// What is entered above the claim, per head.
    pub reclaim_over: Gstr3bTaxAmounts,
    /// What the report says about its figures.
    pub notes: Vec<Rule42Note>,
}

/// The tax periods of `fy` for `cycle`, in order.
fn periods_of(fy: FinancialYear, cycle: ReturnCycle) -> Option<Vec<Period>> {
    let end = fy.end().ok()?;
    let mut out = Vec::new();
    let mut day = fy.start;
    while day <= end {
        let period = tax_period_containing(day, cycle)?;
        out.push(period);
        day = period.to().next_day()?;
    }
    Some(out)
}

/// The refusal of a year in which the registration changes type: Rule 42(2) sums the turnover and
/// the credit of the year, and no text read says whether the composition months count.
fn change_in_year(
    books: &Books,
    gstin: &Gstin,
    fy: FinancialYear,
) -> Result<Option<Unsupported>, GstError> {
    let year = Period::new(fy.start, fy.end()?)?;
    let registration = books
        .company
        .registrations
        .iter()
        .find(|r| r.gstin == *gstin);
    Ok(match registration.map(|r| (r, r.type_over(year))) {
        Some((r, TypeOver::Changes { on })) => Some(Unsupported {
            what: WHAT.to_owned(),
            reason: change_reason(r, year, on),
        }),
        Some((_, TypeOver::Regular | TypeOver::Composition)) | None => None,
    })
}

/// Whether the registration takes effect, or the books begin, after `period` has ended.
fn before_start(books: &Books, gstin: &Gstin, period: Period) -> bool {
    let registered_after = books
        .company
        .registrations
        .iter()
        .find(|r| r.gstin == *gstin)
        .is_some_and(|r| r.effective_from > period.to());
    registered_after || books.company.books_begin > period.to()
}

/// The year's rows and sums, and the periods left out.
type YearRows = (Vec<Rule42YearRow>, CommonCreditInputs, Vec<Period>);

/// The year's inputs and rows from the periods, with what each period's journals reverse.
fn year_rows(
    books: &Books,
    gstin: &Gstin,
    periods: &[Period],
    facts: &ReturnFacts,
    pack: &RulePack,
    marks: &BTreeMap<Date, Rule42Marks>,
) -> Result<Outcome<YearRows>, GstError> {
    let records = supported!(adjustments(books)?);
    let mut sums = CommonCreditInputs {
        total: Gstr3bTaxAmounts::default(),
        non_business: Gstr3bTaxAmounts::default(),
        exempt: Gstr3bTaxAmounts::default(),
        blocked: Gstr3bTaxAmounts::default(),
        taxable_only: Gstr3bTaxAmounts::default(),
        exempt_turnover: Paise::ZERO,
        total_turnover: Paise::ZERO,
        common_partly_non_business: false,
        last_period_turnover: None,
    };
    let mut rows = Vec::new();
    let mut left_out = Vec::new();
    for period in periods {
        if before_start(books, gstin, *period) {
            left_out.push(*period);
            continue;
        }
        let mark = marks.get(&period.from()).copied().unwrap_or_default();
        let basis = supported!(basis_of(books, gstin, *period, facts, pack)?);
        let inputs = supported!(marked_inputs(&basis, &mark, *period)?);
        sums.total = add_amounts(sums.total, inputs.total)?;
        sums.non_business = add_amounts(sums.non_business, mark.non_business)?;
        sums.exempt = add_amounts(sums.exempt, mark.exempt_only)?;
        sums.blocked = add_amounts(sums.blocked, basis.blocked)?;
        sums.taxable_only = add_amounts(sums.taxable_only, mark.taxable_only)?;
        sums.exempt_turnover = sums.exempt_turnover.checked_add(basis.exempt_turnover)?;
        sums.total_turnover = sums.total_turnover.checked_add(basis.total_turnover)?;
        sums.common_partly_non_business |= mark.partly_non_business;
        let entered = entered_sum(
            &records,
            AdjustmentReason::Rule42Monthly,
            period.from(),
            period.to(),
        )?;
        rows.push(Rule42YearRow {
            period: *period,
            total: inputs.total,
            exempt_turnover: basis.exempt_turnover,
            total_turnover: basis.total_turnover,
            entered,
            total_sum: heads_total(inputs.total)?,
            entered_sum: heads_total(entered)?,
        });
    }
    Ok(Outcome::Value((rows, sums, left_out)))
}

/// Rule 42(2) for `fy`: the year's credit worked out again as one, against the reversals the
/// Rule 42 journals of the year made, with what is still to enter and the last day to enter it.
/// The journals are set first against the year's T1 + T2; only what is above that is compared
/// with the final D1 + D2. `today` tells whether the year has ended: if not, the figures are
/// so far and nothing is to be entered, so the entries after the year are not counted.
/// `Unsupported` as [`rule42_month`] for any period of the year, and as
/// [`crate::itc_conditions::rule42_annual_recomputation`]. Tax periods before the registration
/// takes effect or before the books begin are left out and listed in `left_out`.
///
/// `marks` holds what the user marked, by the first day of the tax period.
///
/// # Errors
/// As [`rule42_month`].
pub fn rule42_year(
    books: &Books,
    gstin: &Gstin,
    fy: FinancialYear,
    cycle: Option<ReturnCycle>,
    pack: &RulePack,
    marks: &BTreeMap<Date, Rule42Marks>,
    today: Date,
) -> Result<Outcome<Rule42Year>, GstError> {
    let facts = ReturnFacts::with_cycle(cycle);
    rule42_year_with_facts(books, gstin, fy, &facts, pack, marks, today)
}

/// As [`rule42_year`], with everything the company records about its returns.
///
/// # Errors
/// As [`rule42_month`].
pub fn rule42_year_with_facts(
    books: &Books,
    gstin: &Gstin,
    fy: FinancialYear,
    facts: &ReturnFacts,
    pack: &RulePack,
    marks: &BTreeMap<Date, Rule42Marks>,
    today: Date,
) -> Result<Outcome<Rule42Year>, GstError> {
    // The turnover, the credit and the journals of this registration only: it is a distinct person
    // (CGST Act s.25(4); see `crate::registration`), and `marks` are its own.
    let view = supported!(books_for_return(books, gstin, fy.period()?, WHAT)?);
    let books = view.as_ref();
    let Some(cycle) = facts.cycle else {
        return Ok(no_cycle());
    };
    if let Some(u) = change_in_year(books, gstin, fy)? {
        return Ok(Outcome::Unsupported(u));
    }
    let Some(periods) = periods_of(fy, cycle) else {
        return Ok(Outcome::unsupported(
            WHAT,
            "the year is outside the supported calendar",
        ));
    };
    let (rows, inputs, left_out) =
        supported!(year_rows(books, gstin, &periods, facts, pack, marks)?);
    let reversed_in_months = rows
        .iter()
        .try_fold(Gstr3bTaxAmounts::default(), |sum, row| {
            add_amounts(sum, row.entered)
        })?;
    let exclusive_credit = add_amounts(inputs.non_business, inputs.exempt)?;
    let (exclusive_left, above_exclusive) = split_difference(exclusive_credit, reversed_in_months)?;
    let annual = supported!(rule42_annual_recomputation(&AnnualCommonCreditInputs {
        financial_year: fy,
        year: inputs.clone(),
        monthly_reversals: above_exclusive,
        construction_services_para_5b: false,
        cycle,
    })?);
    let in_progress = today <= fy.end()?;
    let after = if in_progress {
        AfterYear::default()
    } else {
        supported!(entered_after_year(books, fy, &annual)?)
    };
    let notes = year_notes(
        marks,
        &inputs,
        &annual,
        reversed_in_months,
        in_progress,
        &left_out,
    );
    Ok(Outcome::Value(Rule42Year {
        financial_year: fy,
        rows,
        inputs,
        annual,
        reversed_in_months,
        exclusive_credit,
        exclusive_left,
        in_progress,
        left_out,
        entered_additional: after.entered_additional,
        entered_reclaim: after.entered_reclaim,
        additional_left: after.additional_left,
        reclaim_left: after.reclaim_left,
        additional_over: after.additional_over,
        reclaim_over: after.reclaim_over,
        notes,
    }))
}

/// What the journals after the year have entered against the year's result.
#[derive(Debug, Clone, Copy, Default)]
struct AfterYear {
    entered_additional: Gstr3bTaxAmounts,
    entered_reclaim: Gstr3bTaxAmounts,
    additional_left: Gstr3bTaxAmounts,
    reclaim_left: Gstr3bTaxAmounts,
    additional_over: Gstr3bTaxAmounts,
    reclaim_over: Gstr3bTaxAmounts,
}

/// The Rule 42(2) journals dated from 1 April after the year to the end of the last return that
/// can carry the result, set against the additional reversal and the claim.
fn entered_after_year(
    books: &Books,
    fy: FinancialYear,
    annual: &AnnualCommonCredit,
) -> Result<Outcome<AfterYear>, GstError> {
    let records = supported!(adjustments(books)?);
    let window_start = fy.end()?.next_day().unwrap_or(fy.start);
    let window_end = annual.last_return_period.to();
    let entered_additional = entered_sum(
        &records,
        AdjustmentReason::Rule42Excess,
        window_start,
        window_end,
    )?;
    let entered_reclaim = entered_sum(
        &records,
        AdjustmentReason::Rule42Reclaim,
        window_start,
        window_end,
    )?;
    let (additional_left, additional_over) =
        split_difference(annual.additional_reversal, entered_additional)?;
    let (reclaim_left, reclaim_over) = split_difference(annual.credit_to_reclaim, entered_reclaim)?;
    Ok(Outcome::Value(AfterYear {
        entered_additional,
        entered_reclaim,
        additional_left,
        reclaim_left,
        additional_over,
        reclaim_over,
    }))
}

fn year_notes(
    marks: &BTreeMap<Date, Rule42Marks>,
    inputs: &CommonCreditInputs,
    annual: &AnnualCommonCredit,
    reversed_in_months: Gstr3bTaxAmounts,
    in_progress: bool,
    left_out: &[Period],
) -> Vec<Rule42Note> {
    let none = Gstr3bTaxAmounts::default();
    let mut notes = Vec::new();
    if in_progress {
        notes.push(Rule42Note::YearNotOver);
    }
    if !left_out.is_empty() {
        notes.push(Rule42Note::PeriodsLeftOut);
    }
    if marks.values().all(|mark| !mark.any()) {
        notes.push(Rule42Note::NothingMarked);
    }
    if inputs.exempt_turnover.is_zero() {
        notes.push(Rule42Note::NoExemptSupply);
    }
    if annual.final_credit.reversal == none
        && reversed_in_months == none
        && inputs.non_business == none
        && inputs.exempt == none
    {
        notes.push(Rule42Note::NothingToReverse);
    }
    notes.push(Rule42Note::SpecialSuppliesNotSeparated);
    notes
}
