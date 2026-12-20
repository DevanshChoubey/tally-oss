//! Set-off of input tax credit against the output tax of a return period (round s16, engine
//! item E-1): how much of each tax head is paid from the electronic credit ledger and how much is
//! left to pay in cash.
//!
//! # The law
//!
//! Read 2026-11-26.
//!
//! * CGST Act s.49(5) (India Code, `A2017-12.pdf`, Act as amended to 2025): integrated tax credit
//!   pays integrated tax first, and what remains may pay central tax and State/UT tax; central tax
//!   credit pays central tax first and what remains may pay integrated tax; State/UT tax credit
//!   pays State/UT tax first and what remains may pay integrated tax, "only where the balance of
//!   the input tax credit on account of central tax is not available" (provisos to s.49(5)(c)
//!   and (d)); central tax credit never pays State/UT tax and State/UT tax credit never pays
//!   central tax (s.49(5)(e) and (f)).
//! * CGST Act s.49A: central, State and UT tax credit is used only after the integrated tax credit
//!   has been used up fully.
//! * CGST Act s.49B and Rule 88A of the CGST Rules (notification 16/2019-Central Tax, 29 March
//!   2019), explained by CBIC Circular 98/17/2019-GST of 23 April 2019 (para 4 and 5): after the
//!   integrated tax liability, the integrated tax credit may pay central tax and State/UT tax "in
//!   any order and in any proportion". The circular's illustration is the test vector in
//!   `tests/s16_setoff.rs`.
//! * Compensation cess: the credit of cess can be used only to pay cess (Goods and Services Tax
//!   (Compensation to States) Act, 2017 s.11(2) proviso; GST Council flyer "Compensation Cess",
//!   gstcouncil.gov.in, read 2026-11-26).
//! * CGST Act s.170: an amount payable is rounded to the nearest rupee, fifty paise or more going
//!   up. Each tax head is a separate amount (central and State tax are due under separate Acts),
//!   so each head is rounded on its own.
//!
//! # The choice the law leaves open
//!
//! "In any order and in any proportion" leaves the split of spare integrated tax credit between
//! central and State/UT tax to the taxpayer. This engine uses the split that needs the least cash:
//! spare credit first covers what each of the two heads still lacks after its own credit
//! (central first, then State/UT), and any credit that is still spare, which must be used up
//! under s.49A, goes to central tax and then to State/UT tax. The result is always one of the
//! outcomes the circular allows. It is a stated policy, not a rule of the Act.
//!
//! # The electronic credit ledger's opening balance
//!
//! [`set_off_with_opening`] adds the balance the GST portal shows for each tax head at the start
//! of the month, as the caller gives it, to the month's credit before the order above is applied.
//! The unused credit it reports is then the closing balance of the month's set-off. Without a
//! balance it is exactly [`set_off`]. The balance is an input: this module never assumes one, and
//! whoever calls it must say that no balance was given instead of showing a closing figure.
//!
//! # Rule 86B (the one per cent cash rule)
//!
//! [`set_off_rule_86b`] builds the rule. Source: Rule 86B of the CGST Rules, 2017 on CBIC's tax
//! information portal (taxinformation.cbic.gov.in, "Rule 86B", chapter IX), read 2026-12-18. The
//! page's notes give two changes only: insertion of the rule by notification 94/2020-Central Tax
//! of 22 December 2020, in force from 1 January 2021, and insertion of clause (f) of the first
//! proviso by notification 20/2025-Central Tax of 31 December 2025, in force from 1 February
//! 2026. So between those dates the text is the one below. The rule says:
//!
//! * It applies to a registered person whose "value of taxable supply other than exempt supply and
//!   zero-rated supply" in a month is more than fifty lakh rupees. That is table 3.1(a) of the
//!   return (taxable value; nil rated, exempt, non-GST and zero rated supplies are not in it).
//! * Such a person may not use the electronic credit ledger to pay output tax beyond ninety-nine
//!   per cent of "such tax liability", so at least one per cent of it is paid in cash. This module
//!   takes the percentage on the output tax of tables 3.1(a) and 3.1(b) (integrated, central and
//!   State/UT tax, CGST Act s.2(82)), not on reverse-charge tax, which is cash anyway (s.49(4)).
//! * Before 1 January 2021 the rule does not exist.
//! * The rule's own words for clause (d): output tax discharged through the electronic cash ledger
//!   "in excess of 1% of the total output tax liability, applied cumulatively, upto the said month
//!   in the current financial year".
//! * The restriction does not apply where (a) the person, or its proprietor, karta, managing
//!   director or two partners, whole-time director, member of the managing committee or trustees,
//!   paid more than one lakh rupees as income tax in each of the last two financial years whose
//!   return time limit under s.139(1) of the Income-tax Act has expired; (b) the person received
//!   a refund of more than one lakh rupees in the preceding financial year of unutilised credit
//!   under clause (i) of the first proviso to s.54(3); (c) the same under clause (ii); (d) the
//!   person paid output tax through the electronic cash ledger more than one per cent of the
//!   total output tax liability, "applied cumulatively" up to the month in the financial year; (e)
//!   the person is a Government Department, a public sector undertaking, a local authority or a
//!   statutory body; and, from 1 February 2026, (f) a person other than a manufacturer, "only in
//!   respect of goods specified under rule 31D" on which the supplier paid tax on the retail sale
//!   price. A further proviso lets the Commissioner or an officer he authorises remove the
//!   restriction after verification.
//!
//! Every exception is an answer the caller gives ([`Rule86bAnswers`]). The module never assumes
//! one. An exception the caller has not answered stays `Unsupported` with the reason, unless the
//! result is the same either way: the rule changes nothing when the credit the set-off uses is
//! already at most ninety-nine per cent of the output tax, and an exception that applies leaves
//! the plain set-off.
//!
//! Choices this module makes where the rule's words leave room, each stated here:
//!
//! * Clause (d) is read two ways, with and without the month's own cash payment in the
//!   cumulative figures. If the two readings disagree the result is `Unsupported`.
//! * Clause (f) exempts only some goods, which this module cannot split; an answer that the
//!   person supplies such goods as a non-manufacturer is `Unsupported`.
//! * When the cap applies, the cash the cap requires is taken first on integrated tax, then
//!   central tax, then State/UT tax, and the credit is set off against the rest in the order
//!   above. That split is a stated policy, not a rule of the Act. The cash cells are rounded
//!   (s.170) and the rounded cells must still reach one per cent, or the result is `Unsupported`.
//! * Cess: whether compensation cess counts as "output tax" is not settled by the rule's words,
//!   so a month that has cess liability and needs the cap worked out is `Unsupported`.
//! * A period longer than a month (a quarter) whose supplies are over the limit is `Unsupported`:
//!   the test is monthly and the months are not separated here.
//!
//! # What is not modelled
//!
//! The balance in the electronic credit ledger is an input (it is not stored in the company
//! file), earlier periods' set-off, and the electronic cash ledger.

use ledgerly_core::{Date, MoneyError, Month, Outcome, Paise, Period};

use crate::GstError;
use crate::gstr3b::Gstr3bTaxAmounts;

/// `true` when s.49A is in force on `day`: the CGST (Amendment) Act, 2018 brought it in from
/// 1 February 2019 (Circular 98/17/2019-GST para 1). Set-off before it followed the older s.49(5)
/// order, which this module does not work out.
#[must_use]
pub fn section_49a_in_force(day: Date) -> bool {
    day.year() > 2019 || (day.year() == 2019 && day.month() != Month::January)
}

/// The result of setting credit off against liability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetOff {
    /// Tax left to pay after the credit was used, to the paisa. This is the liability not
    /// covered by credit.
    pub left_to_pay: Gstr3bTaxAmounts,
    /// Tax payable in cash, each head rounded to the rupee (CGST Act s.170).
    pub cash_payable: Gstr3bTaxAmounts,
    /// Credit that was not needed, by head.
    pub credit_unused: Gstr3bTaxAmounts,
}

impl SetOff {
    /// The four heads of [`SetOff::cash_payable`] added.
    ///
    /// # Errors
    /// [`GstError::Money`] on overflow.
    pub fn cash_total(&self) -> Result<Paise, GstError> {
        let c = self.cash_payable;
        Ok(c.integrated
            .checked_add(c.central)?
            .checked_add(c.state_ut)?
            .checked_add(c.cess)?)
    }
}

/// Rounds an amount of paise to the nearest rupee, fifty paise or more going up (s.170).
///
/// # Errors
/// [`GstError::Money`] on overflow.
pub fn round_to_rupee(amount: Paise) -> Result<Paise, GstError> {
    let paise = amount.get();
    let rem = paise.rem_euclid(100);
    let base = paise.checked_sub(rem).ok_or(MoneyError::Overflow)?;
    let rounded = if rem >= 50 {
        base.checked_add(100).ok_or(MoneyError::Overflow)?
    } else {
        base
    };
    Ok(Paise::new(rounded))
}

fn min(a: Paise, b: Paise) -> Paise {
    if a <= b { a } else { b }
}

/// Moves `amount` from `credit` to `liability`, never more than either holds.
fn pay(credit: &mut Paise, liability: &mut Paise, amount: Paise) -> Result<(), GstError> {
    let used = min(min(amount, *credit), *liability);
    *credit = credit.checked_sub(used)?;
    *liability = liability.checked_sub(used)?;
    Ok(())
}

/// Moves as much of `credit` to `liability` as `liability` holds.
fn pay_all(credit: &mut Paise, liability: &mut Paise) -> Result<(), GstError> {
    let all = *credit;
    pay(credit, liability, all)
}

/// What a head still lacks after its own credit pays it.
fn shortfall(liability: Paise, own_credit: Paise) -> Result<Paise, GstError> {
    if liability > own_credit {
        Ok(liability.checked_sub(own_credit)?)
    } else {
        Ok(Paise::ZERO)
    }
}

/// Sets `credit` off against `liability` in the order of CGST Act s.49(5), s.49A and Rule 88A
/// (see the module docs), and rounds what is left to pay under s.170.
///
/// Both arguments must hold no negative amount.
///
/// # Errors
/// [`GstError::Invalid`] when an amount is negative, [`GstError::Money`] on overflow.
pub fn set_off(liability: Gstr3bTaxAmounts, credit: Gstr3bTaxAmounts) -> Result<SetOff, GstError> {
    for (name, amount) in [
        ("liability.integrated", liability.integrated),
        ("liability.central", liability.central),
        ("liability.state_ut", liability.state_ut),
        ("liability.cess", liability.cess),
        ("credit.integrated", credit.integrated),
        ("credit.central", credit.central),
        ("credit.state_ut", credit.state_ut),
        ("credit.cess", credit.cess),
    ] {
        if amount.is_negative() {
            return Err(GstError::Invalid {
                field: name.to_owned(),
                reason: "set-off takes amounts that are not negative".to_owned(),
            });
        }
    }
    let (mut li, mut lc, mut ls, mut lx) = (
        liability.integrated,
        liability.central,
        liability.state_ut,
        liability.cess,
    );
    let (mut ci, mut cc, mut cs, mut cx) = (
        credit.integrated,
        credit.central,
        credit.state_ut,
        credit.cess,
    );
    // s.49(5)(a): integrated tax credit pays integrated tax first.
    pay_all(&mut ci, &mut li)?;
    // s.49A and Rule 88A: what is left of it must be used up before any other credit, on central
    // and State/UT tax in any order and proportion. Least-cash split (module docs).
    let for_central = min(ci, shortfall(lc, cc)?);
    pay(&mut ci, &mut lc, for_central)?;
    let for_state = min(ci, shortfall(ls, cs)?);
    pay(&mut ci, &mut ls, for_state)?;
    pay_all(&mut ci, &mut lc)?;
    pay_all(&mut ci, &mut ls)?;
    // s.49(5)(b) to (d): central and State/UT credit pay their own tax first, then integrated
    // tax; State/UT credit pays integrated tax only when no central credit is left.
    pay_all(&mut cc, &mut lc)?;
    pay_all(&mut cs, &mut ls)?;
    pay_all(&mut cc, &mut li)?;
    pay_all(&mut cs, &mut li)?;
    // Compensation cess credit pays cess only.
    pay_all(&mut cx, &mut lx)?;
    let left_to_pay = Gstr3bTaxAmounts {
        integrated: li,
        central: lc,
        state_ut: ls,
        cess: lx,
    };
    Ok(SetOff {
        left_to_pay,
        cash_payable: Gstr3bTaxAmounts {
            integrated: round_to_rupee(li)?,
            central: round_to_rupee(lc)?,
            state_ut: round_to_rupee(ls)?,
            cess: round_to_rupee(lx)?,
        },
        credit_unused: Gstr3bTaxAmounts {
            integrated: ci,
            central: cc,
            state_ut: cs,
            cess: cx,
        },
    })
}

/// Adds two amounts head by head.
fn add_heads(a: Gstr3bTaxAmounts, b: Gstr3bTaxAmounts) -> Result<Gstr3bTaxAmounts, GstError> {
    Ok(Gstr3bTaxAmounts {
        integrated: a.integrated.checked_add(b.integrated)?,
        central: a.central.checked_add(b.central)?,
        state_ut: a.state_ut.checked_add(b.state_ut)?,
        cess: a.cess.checked_add(b.cess)?,
    })
}

/// Takes `b` from `a` head by head.
fn sub_heads(a: Gstr3bTaxAmounts, b: Gstr3bTaxAmounts) -> Result<Gstr3bTaxAmounts, GstError> {
    Ok(Gstr3bTaxAmounts {
        integrated: a.integrated.checked_sub(b.integrated)?,
        central: a.central.checked_sub(b.central)?,
        state_ut: a.state_ut.checked_sub(b.state_ut)?,
        cess: a.cess.checked_sub(b.cess)?,
    })
}

/// Integrated, central and State/UT tax added; cess is left out.
fn sum_three(a: Gstr3bTaxAmounts) -> Result<Paise, GstError> {
    Ok(a.integrated
        .checked_add(a.central)?
        .checked_add(a.state_ut)?)
}

/// `true` when `cash` is at least one per cent of `tax`, compared exactly.
fn at_least_one_percent(cash: Paise, tax: Paise) -> bool {
    i128::from(cash.get()) * 100 >= i128::from(tax.get())
}

/// `true` when `cash` is more than one per cent of `tax`, compared exactly.
fn more_than_one_percent(cash: Paise, tax: Paise) -> bool {
    i128::from(cash.get()) * 100 > i128::from(tax.get())
}

/// One per cent of `tax`, rounded up to the paisa.
fn one_percent_rounded_up(tax: Paise) -> Result<Paise, GstError> {
    let up = (i128::from(tax.get()) + 99) / 100;
    let paise = i64::try_from(up).map_err(|_| MoneyError::Overflow)?;
    Ok(Paise::new(paise))
}

/// The month's `credit` and the portal's `opening` balance of the electronic credit ledger added
/// head by head; `credit` alone when no balance is given.
///
/// # Errors
/// [`GstError::Invalid`] when the balance is negative, [`GstError::Money`] on overflow.
pub fn credit_with_opening(
    credit: Gstr3bTaxAmounts,
    opening: Option<Gstr3bTaxAmounts>,
) -> Result<Gstr3bTaxAmounts, GstError> {
    let Some(opening) = opening else {
        return Ok(credit);
    };
    for (name, amount) in [
        ("opening.integrated", opening.integrated),
        ("opening.central", opening.central),
        ("opening.state_ut", opening.state_ut),
        ("opening.cess", opening.cess),
    ] {
        if amount.is_negative() {
            return Err(GstError::Invalid {
                field: name.to_owned(),
                reason: "the credit ledger balance is not negative".to_owned(),
            });
        }
    }
    add_heads(credit, opening)
}

/// The `credit` left to set off after the Rule 37(1) reversal `reversal` of table 4(B)(2) in the
/// same return (CBIC Circular 170/02/2022-GST para 4.3 C, D): head by head, credit the return
/// reverses cannot pay tax. `Unsupported` when the reversal is more than the credit in a head:
/// the credit ledger would be debited, which is not worked out.
///
/// # Errors
/// [`GstError::Money`] on overflow.
pub fn credit_after_reversal(
    credit: Gstr3bTaxAmounts,
    reversal: Gstr3bTaxAmounts,
) -> Result<Outcome<Gstr3bTaxAmounts>, GstError> {
    let left = sub_heads(credit, reversal)?;
    if [left.integrated, left.central, left.state_ut, left.cess]
        .iter()
        .any(|p| p.is_negative())
    {
        return Ok(Outcome::unsupported(
            "GSTR-3B payment of tax",
            "the Rule 37 reversal of table 4(B)(2) is more than the credit available in a tax \
             head, so the credit ledger would be debited; that is not worked out",
        ));
    }
    Ok(Outcome::Value(left))
}

/// Sets the month's `credit` and the portal's opening balance of the electronic credit ledger
/// off against `liability` (see the module docs). With `opening` `None` this is exactly
/// [`set_off`]. The unused credit of the result is the ledger's closing balance of the month
/// only when `opening` was given.
///
/// # Errors
/// [`GstError::Invalid`] when an amount is negative, [`GstError::Money`] on overflow.
pub fn set_off_with_opening(
    liability: Gstr3bTaxAmounts,
    credit: Gstr3bTaxAmounts,
    opening: Option<Gstr3bTaxAmounts>,
) -> Result<SetOff, GstError> {
    set_off(liability, credit_with_opening(credit, opening)?)
}

/// What the caller answers for the payment of tax of GSTR-3B beyond the books and the 2B file.
/// `PaymentInputs::default()` answers nothing, and the payment is then worked out as before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PaymentInputs {
    /// The balance of the electronic credit ledger the GST portal shows for each tax head at the
    /// start of the month, before the month's own credit. `None` when it was not given: nothing
    /// is then assumed and no closing balance is reported.
    pub opening_credit: Option<Gstr3bTaxAmounts>,
    /// The exceptions of Rule 86B.
    pub rule_86b: Rule86bAnswers,
}

/// Taxable supplies of one month above which Rule 86B applies: fifty lakh rupees, in paise.
pub const RULE_86B_TURNOVER_LIMIT: Paise = Paise::new(500_000_000);

/// `true` when Rule 86B exists on `day`: from 1 January 2021 (notification 94/2020-Central Tax).
#[must_use]
pub fn rule_86b_in_force(day: Date) -> bool {
    on_or_after(day, 2021, 1, 1)
}

/// `true` when clause (f) of Rule 86B's first proviso exists on `day`: from 1 February 2026
/// (notification 20/2025-Central Tax).
#[must_use]
pub fn rule_86b_clause_f_in_force(day: Date) -> bool {
    on_or_after(day, 2026, 2, 1)
}

fn on_or_after(day: Date, year: i32, month: u8, d: u8) -> bool {
    (day.year(), u8::from(day.month()), day.day()) >= (year, month, d)
}

/// What the caller says of the cumulative figures of the financial year before the month, for
/// clause (d) of Rule 86B's first proviso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rule86bEarlierMonths {
    /// Output tax discharged through the electronic cash ledger in the earlier months of the
    /// financial year (not reverse-charge tax, which is not output tax).
    pub cash_paid: Paise,
    /// Total output tax liability of the earlier months of the financial year.
    pub output_tax: Paise,
}

/// The exceptions of Rule 86B, each an answer the caller gives. `None` is "not answered".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rule86bAnswers {
    /// Clause (a): the person or its proprietor, karta, managing director, two partners,
    /// whole-time director, managing committee member or trustees paid more than one lakh rupees
    /// as income tax in each of the last two financial years whose return time limit has expired.
    pub income_tax_over_one_lakh_two_years: Option<bool>,
    /// Clause (b): a refund of more than one lakh rupees in the preceding financial year under
    /// clause (i) of the first proviso to s.54(3).
    pub refund_over_one_lakh_clause_i: Option<bool>,
    /// Clause (c): the same under clause (ii) of the first proviso to s.54(3).
    pub refund_over_one_lakh_clause_ii: Option<bool>,
    /// Clause (d): the earlier months' cumulative figures.
    pub earlier_months: Option<Rule86bEarlierMonths>,
    /// Clause (e): a Government Department, public sector undertaking, local authority or
    /// statutory body.
    pub public_body: Option<bool>,
    /// The Commissioner's order removing the restriction (the further proviso).
    pub removed_by_commissioner: Option<bool>,
    /// Clause (f), asked only for a period from 1 February 2026: the person is not a manufacturer
    /// and supplies goods of rule 31D on which the supplier paid tax on the retail sale price.
    pub non_manufacturer_of_rule_31d_goods: Option<bool>,
}

/// The exception that took Rule 86B off a period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule86bException {
    /// Clause (a).
    IncomeTaxPaid,
    /// Clause (b).
    RefundClauseI,
    /// Clause (c).
    RefundClauseIi,
    /// Clause (d).
    CashPaidOverOnePercent,
    /// Clause (e).
    PublicBody,
    /// The Commissioner's order.
    RemovedByCommissioner,
}

/// How Rule 86B stood for a period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule86bStatus {
    /// The period ends before 1 January 2021.
    NotInForce,
    /// The month's taxable supplies are not more than fifty lakh rupees.
    TurnoverNotOverLimit,
    /// The set-off already leaves at least one per cent of the output tax in cash.
    CreditUseWithinNinetyNinePercent,
    /// An exception applies, so the plain set-off stands.
    Exempt(Rule86bException),
    /// The cap applies and the set-off was redone under it.
    Capped,
}

/// A set-off with how Rule 86B stood.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule86bResult {
    /// How the rule stood.
    pub status: Rule86bStatus,
    /// The set-off, capped when `status` is [`Rule86bStatus::Capped`].
    pub set_off: SetOff,
}

const RULE_86B: &str = "GSTR-3B payment: Rule 86B (one per cent cash)";

/// What the exceptions of Rule 86B come to for a month the cap bites on.
enum Exceptions {
    /// An exception applies.
    Exempt(Rule86bException),
    /// The cap applies.
    CapApplies,
    /// Cannot be told, with the reason.
    Refused(String),
}

/// The three tax heads the cap is taken on.
#[derive(Clone, Copy)]
enum Head {
    Integrated,
    Central,
    StateUt,
}

fn head_of(a: Gstr3bTaxAmounts, head: Head) -> Paise {
    match head {
        Head::Integrated => a.integrated,
        Head::Central => a.central,
        Head::StateUt => a.state_ut,
    }
}

fn set_head(a: &mut Gstr3bTaxAmounts, head: Head, value: Paise) {
    match head {
        Head::Integrated => a.integrated = value,
        Head::Central => a.central = value,
        Head::StateUt => a.state_ut = value,
    }
}

/// How clause (d) stands.
enum ClauseD {
    Holds,
    Fails,
    /// The two readings of "upto the said month" give different answers.
    Differs,
}

/// Clause (d), read with and without the month's own cash payment in the cumulative figures.
fn clause_d(
    earlier: Rule86bEarlierMonths,
    cash_month: Paise,
    tax_month: Paise,
) -> Result<ClauseD, GstError> {
    if earlier.cash_paid.is_negative() || earlier.output_tax.is_negative() {
        return Err(GstError::Invalid {
            field: "earlier_months".to_owned(),
            reason: "the earlier months' cash and output tax are not negative".to_owned(),
        });
    }
    let without = more_than_one_percent(earlier.cash_paid, earlier.output_tax);
    let with = more_than_one_percent(
        earlier.cash_paid.checked_add(cash_month)?,
        earlier.output_tax.checked_add(tax_month)?,
    );
    Ok(match (without, with) {
        (true, true) => ClauseD::Holds,
        (false, false) => ClauseD::Fails,
        (true, false) | (false, true) => ClauseD::Differs,
    })
}

/// The exceptions the caller has not answered.
fn unanswered(answers: &Rule86bAnswers, clause_f: bool) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    if answers.income_tax_over_one_lakh_two_years.is_none() {
        out.push("clause (a), income tax paid in the last two financial years");
    }
    if answers.refund_over_one_lakh_clause_i.is_none() {
        out.push("clause (b), refund under s.54(3) first proviso clause (i)");
    }
    if answers.refund_over_one_lakh_clause_ii.is_none() {
        out.push("clause (c), refund under s.54(3) first proviso clause (ii)");
    }
    if answers.earlier_months.is_none() {
        out.push(
            "clause (d), cash paid and output tax of the earlier months of the financial year",
        );
    }
    if answers.public_body.is_none() {
        out.push("clause (e), Government Department, public sector undertaking, local authority or statutory body");
    }
    if answers.removed_by_commissioner.is_none() {
        out.push("the Commissioner's order removing the restriction");
    }
    if clause_f && answers.non_manufacturer_of_rule_31d_goods.is_none() {
        out.push("clause (f), non-manufacturer supplying rule 31D goods");
    }
    out
}

fn refused(reason: impl Into<String>) -> Exceptions {
    Exceptions::Refused(reason.into())
}

/// The exceptions of Rule 86B for a month whose plain set-off pays under one per cent in cash.
fn check_exceptions(
    period: Period,
    liability: Gstr3bTaxAmounts,
    tax_three: Paise,
    plain: SetOff,
    answers: &Rule86bAnswers,
) -> Result<Exceptions, GstError> {
    let yes = [
        (
            answers.income_tax_over_one_lakh_two_years,
            Rule86bException::IncomeTaxPaid,
        ),
        (
            answers.refund_over_one_lakh_clause_i,
            Rule86bException::RefundClauseI,
        ),
        (
            answers.refund_over_one_lakh_clause_ii,
            Rule86bException::RefundClauseIi,
        ),
        (answers.public_body, Rule86bException::PublicBody),
        (
            answers.removed_by_commissioner,
            Rule86bException::RemovedByCommissioner,
        ),
    ];
    for (answer, exception) in yes {
        if answer == Some(true) {
            return Ok(Exceptions::Exempt(exception));
        }
    }
    if !liability.cess.is_zero() {
        return Ok(refused(
            "the month has compensation cess to pay and the rule's words do not settle whether cess is output tax for its one per cent, so the cap is not worked out",
        ));
    }
    if let Some(earlier) = answers.earlier_months {
        match clause_d(earlier, sum_three(plain.cash_payable)?, tax_three)? {
            ClauseD::Holds => {
                return Ok(Exceptions::Exempt(Rule86bException::CashPaidOverOnePercent));
            }
            ClauseD::Differs => {
                return Ok(refused(
                    "clause (d) is met if the month's own cash payment counts towards the cumulative one per cent and not if it does not; the rule's words (\"applied cumulatively, upto the said month\") are not settled here",
                ));
            }
            ClauseD::Fails => {}
        }
    }
    let clause_f = rule_86b_clause_f_in_force(period.from());
    if clause_f && answers.non_manufacturer_of_rule_31d_goods == Some(true) {
        return Ok(refused(
            "clause (f) exempts the person only for rule 31D goods, and the set-off is not split by goods",
        ));
    }
    let missing = unanswered(answers, clause_f);
    if missing.is_empty() {
        return Ok(Exceptions::CapApplies);
    }
    Ok(refused(format!(
        "the credit used is over ninety-nine per cent of the output tax of a month above fifty lakh rupees, so Rule 86B caps it unless an exception applies; not answered: {}",
        missing.join("; ")
    )))
}

/// The set-off of [`set_off`] under Rule 86B (see the module docs). `credit` holds everything
/// the credit ledger can pay with (the month's credit and the opening balance if given).
/// `taxable_turnover` is the taxable value of table 3.1(a) for the period.
///
/// The one per cent is tested on the cash cells as they are paid, each rounded to the rupee
/// (s.170), not on the unrounded figures.
///
/// # Errors
/// [`GstError::Invalid`] when an amount is negative, [`GstError::Money`] on overflow.
pub fn set_off_rule_86b(
    period: Period,
    taxable_turnover: Paise,
    liability: Gstr3bTaxAmounts,
    credit: Gstr3bTaxAmounts,
    answers: &Rule86bAnswers,
) -> Result<Outcome<Rule86bResult>, GstError> {
    let plain = set_off(liability, credit)?;
    let done = |status: Rule86bStatus| -> Result<Outcome<Rule86bResult>, GstError> {
        Ok(Outcome::Value(Rule86bResult {
            status,
            set_off: plain,
        }))
    };
    if !rule_86b_in_force(period.to()) {
        return done(Rule86bStatus::NotInForce);
    }
    if taxable_turnover <= RULE_86B_TURNOVER_LIMIT {
        // No month of the period can be over the limit when the whole period is not.
        return done(Rule86bStatus::TurnoverNotOverLimit);
    }
    let one_month =
        period.from().year() == period.to().year() && period.from().month() == period.to().month();
    if !one_month {
        return Ok(Outcome::unsupported(
            RULE_86B,
            "the taxable supplies of the period are over fifty lakh rupees and the period is longer than a month, so the monthly test of Rule 86B cannot be made here",
        ));
    }
    let tax_three = sum_three(liability)?;
    let cash_three = sum_three(plain.cash_payable)?;
    let tax_all = tax_three.checked_add(liability.cess)?;
    let cash_all = cash_three.checked_add(plain.cash_payable.cess)?;
    if at_least_one_percent(cash_three, tax_three) && at_least_one_percent(cash_all, tax_all) {
        return done(Rule86bStatus::CreditUseWithinNinetyNinePercent);
    }
    match check_exceptions(period, liability, tax_three, plain, answers)? {
        Exceptions::Exempt(exception) => done(Rule86bStatus::Exempt(exception)),
        Exceptions::Refused(reason) => Ok(Outcome::unsupported(RULE_86B, reason)),
        Exceptions::CapApplies => cap_credit_use(liability, credit, tax_three, plain),
    }
}

/// The set-off with `cash_first` of each head paid in cash before any credit is used, and the
/// cash that leaves in the three tax heads, each head's cell rounded to the rupee.
fn with_cash_first(
    liability: Gstr3bTaxAmounts,
    credit: Gstr3bTaxAmounts,
    cash_first: Gstr3bTaxAmounts,
) -> Result<(SetOff, Paise), GstError> {
    let result = set_off(sub_heads(liability, cash_first)?, credit)?;
    let heads = add_heads(result.left_to_pay, cash_first)?;
    let cash = round_to_rupee(heads.integrated)?
        .checked_add(round_to_rupee(heads.central)?)?
        .checked_add(round_to_rupee(heads.state_ut)?)?;
    Ok((result, cash))
}

/// Paise rounded up to a whole rupee.
fn up_to_rupee(amount: Paise) -> Result<Paise, GstError> {
    let up = amount.get().checked_add(99).ok_or(MoneyError::Overflow)? / 100;
    Ok(Paise::new(up.checked_mul(100).ok_or(MoneyError::Overflow)?))
}

/// Raises the cash taken first on `head` so that the rounded cash grows towards `target`; keeps
/// the change only if the cash grew. Returns the set-off and cash to carry on with.
fn raise_head(
    liability: Gstr3bTaxAmounts,
    credit: Gstr3bTaxAmounts,
    cash_first: &mut Gstr3bTaxAmounts,
    head: Head,
    target: Paise,
    now: (SetOff, Paise),
) -> Result<(SetOff, Paise), GstError> {
    let (mut best, mut best_cash) = now;
    // What the head pays in cash now: moving cash first on it only adds cash above that.
    let total = head_of(best.left_to_pay, head).checked_add(head_of(*cash_first, head))?;
    let ceiling = head_of(liability, head);
    let need = shortfall(target, best_cash)?;
    // First the exact shortfall; if rounding to the rupee eats it, a rupee or two more.
    let bumps = [need, up_to_rupee(need)?.checked_add(Paise::new(100))?];
    for extra in bumps {
        if shortfall(target, best_cash)?.is_zero() {
            break;
        }
        let saved = *cash_first;
        set_head(cash_first, head, min(ceiling, total.checked_add(extra)?));
        let (r, cash) = with_cash_first(liability, credit, *cash_first)?;
        if cash > best_cash {
            best = r;
            best_cash = cash;
        } else {
            *cash_first = saved;
        }
    }
    Ok((best, best_cash))
}

/// Redoes the set-off so that at least one per cent of the output tax is paid in cash: the
/// extra cash is taken first on integrated, then central, then State/UT tax (module docs).
fn cap_credit_use(
    liability: Gstr3bTaxAmounts,
    credit: Gstr3bTaxAmounts,
    tax_three: Paise,
    plain: SetOff,
) -> Result<Outcome<Rule86bResult>, GstError> {
    let target = one_percent_rounded_up(tax_three)?;
    let mut cash_first = Gstr3bTaxAmounts::default();
    let mut state = (plain, sum_three(plain.cash_payable)?);
    for head in [Head::Integrated, Head::Central, Head::StateUt] {
        state = raise_head(liability, credit, &mut cash_first, head, target, state)?;
    }
    let (result, _) = state;
    let left_to_pay = add_heads(result.left_to_pay, cash_first)?;
    let cash_payable = Gstr3bTaxAmounts {
        integrated: round_to_rupee(left_to_pay.integrated)?,
        central: round_to_rupee(left_to_pay.central)?,
        state_ut: round_to_rupee(left_to_pay.state_ut)?,
        cess: round_to_rupee(left_to_pay.cess)?,
    };
    if !at_least_one_percent(sum_three(cash_payable)?, tax_three) {
        return Ok(Outcome::unsupported(
            RULE_86B,
            "the credit cannot be held back to leave one per cent of the output tax in cash",
        ));
    }
    Ok(Outcome::Value(Rule86bResult {
        status: Rule86bStatus::Capped,
        set_off: SetOff {
            left_to_pay,
            cash_payable,
            credit_unused: result.credit_unused,
        },
    }))
}
