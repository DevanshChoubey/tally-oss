//! The composition levy's quarterly statement (FORM GST CMP-08) and annual return (FORM GSTR-4)
//! (round s23): the central tax of Rule 7, the due dates of Rule 62, and the working of CMP-08
//! table 3 from the books ([`build_cmp08`]).
//!
//! # CMP-08
//!
//! FORM GST CMP-08 was read in CBIC's CGST Rules Part-B forms as amended to 1 June 2021
//! (cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-B-Forms.pdf, read 2026-11-28; later
//! amendments not read). Table 3 is the "Summary of self-assessed liability (net of advances,
//! credit and debit notes and any other adjustment due to amendments etc.)":
//!
//! * Row 1, "Outward supplies (including exempt supplies)": the company's sales whose time of
//!   supply is in the quarter, read as bills of supply (CGST Act s.31(3)(c), no tax collected,
//!   s.10(4); see `compute::bill_of_supply_value`), less its credit notes (instruction
//!   2), exempt lines included (s.2(47)). Central tax is Rule 7's on that turnover for the given
//!   category and State tax the State rule's (the States and Union territories in `STATE_RULES`, [`cmp08_state_tax_payable`]),
//!   each rounded off to the nearest rupee (CGST Act s.170); integrated tax is zero, every
//!   supply counted being intra-State; cess is nil (Compensation Cess Act s.8(1) proviso). A receipt in the quarter carrying an advance, a post-dated voucher,
//!   and a net below zero (instruction 4 carries it to the next quarter) make the row
//!   `Unsupported`.
//! * Row 2, "Inward supplies attracting reverse charge including import of services": s.10(1)
//!   is "subject to the provisions of sub-sections (3) and (4) of section 9" (CGST Act as passed,
//!   cbic-gst.gov.in, read 2026-11-28), so reverse charge still applies, but the pack's recipient
//!   conditions are not checked for a composition taxpayer. The row is nil when no purchase is
//!   under reverse charge, and `Unsupported` otherwise, or with an import or a debit note.
//! * Row 3 is rows 1 + 2, so it is `Unsupported` while row 1's State/UT tax is. Rows 4 (interest)
//!   and 5 (tax and interest paid) are not worked out: the books keep neither.
//! * From the quarter October to December 2026 the table is the one substituted by Notification
//!   05/2026-Central Tax para 27 (26 Oct 2026, in force 1 Nov 2026; taxinformation.cbic.gov.in,
//!   read 2026-11-28; its corrigenda of 18 and 25 Nov 2026 change nothing in CMP-08): row 1 is
//!   goods, 1(a) services other than through an ECO liable under s.9(5), 1(b) services through
//!   such an ECO (no tax, instruction 3C), and row 3 is 1 + 1(a) + 2 ([`Cmp08Layout`]). A line
//!   is a service when its HSN code is a SAC; a line with no code makes row 1 `Unsupported`, and
//!   any service makes rows 1, 1(a), 1(b) and 3 `Unsupported`, because the books do not record
//!   whether a sale went through an electronic commerce operator.
//!
//! # The law
//!
//! Read on CBIC's tax information portal (taxinformation.cbic.gov.in) on 2026-11-28:
//!
//! * Rule 7 of the CGST Rules, its Table substituted w.e.f. 01.04.2020 by Notification
//!   50/2020-CT: central tax at half per cent of the turnover in the State or Union territory for
//!   manufacturers (sl.1), two and a half per cent of it for suppliers of Schedule II para 6(b)
//!   supplies (sl.2), half per cent of the turnover of taxable supplies for any other s.10(1)/(2)
//!   supplier (sl.3), and three per cent of the turnover of supplies for a person under s.10(2A)
//!   (sl.4).
//! * Rule 62(1), substituted by Notification 20/2019-CT dated 23.04.2019: CMP-08 "till the 18th
//!   day of the month succeeding such quarter"; GSTR-4 "till the thirtieth day of April following
//!   the end of such financial year"; by the proviso inserted by Notification 12/2024-CT, for
//!   FY 2024-25 onwards "till the thirtieth day of June following the end of such financial year".
//!
//! # Not decided
//!
//! * State and union territory tax outside Maharashtra, Gujarat, Telangana and the Andaman and
//!   Nicobar Islands: those State GST Rules and UTGST Rules were not read, so their half of the
//!   levy is `Unsupported`, naming the State.
//! * A quarter before 1 April 2020 (the earlier Rule 7 Table was not read), and a quarter or year
//!   that ended before the 2019 substitution of Rule 62.
//! * Rounding: [`cmp08_central_tax`] gives Rule 7's exact amount and refuses a fraction of a
//!   paisa; the working rounds each row's tax off to the nearest rupee under s.170 (rows 1 and
//!   1(a); row 2 is nil whenever it is a value, so row 3's sum is already in whole rupees).
//! * Due dates extended by notification: only the dates in the rule text are given.
//! * The category: the books do not record one, so [`build_cmp08`] takes it as an input. Voucher
//!   tax still refuses a composition company's sale, which has no shape in the tax breakup.

use crate::GstError;
use crate::composition_option::Cancellations;
use crate::compute::bill_of_supply_value;
use crate::own_transfers::books_for_return;
use crate::pack::RulePack;
use crate::registration_type::{
    composition_part, note_across_change, sale_against_regular_advance,
};
use crate::stray_outward::stray_outward;
use crate::voucher_label::voucher_label;
use ledgerly_core::{Date, FinancialYear, Gstin, Outcome, Paise, Period, StateCode, VoucherId};
use ledgerly_model::{BaseVoucherKind, BillRefKind, Books, Masters, Voucher, VoucherStatus};
use time::Month;
use time::macros::date;

/// The day Rule 7's substituted Table comes into force (Notification 50/2020-CT).
const RULE_7_FROM: Date = date!(2020 - 04 - 01);

/// Notification 20/2019-CT, which substituted Rule 62(1).
const RULE_62_TEXT: Date = date!(2019 - 04 - 23);

/// The first financial year the Rule 62 proviso (30 June) covers starts on this day.
const GSTR4_JUNE_FROM: Date = date!(2024 - 04 - 01);

/// The first quarter whose statement has the table 3 substituted by Notification 05/2026-CT
/// (in force 1 November 2026): October to December 2026, due 18 January 2027. The statement for
/// July to September 2026 is due on 18 October 2026, before the substitution.
const SERVICES_SPLIT_FROM: Date = date!(2026 - 10 - 01);

/// Which table 3 a CMP-08 statement has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cmp08Layout {
    /// Rows 1 (all outward supplies), 2 and 3 = 1 + 2, as amended to 1 June 2021.
    Original,
    /// Rows 1 (goods), 1(a) (services, other than through an ECO liable under s.9(5)), 1(b)
    /// (services through such an ECO), 2 and 3 = 1 + 1(a) + 2, as substituted by Notification
    /// 05/2026-CT para 27, for quarters from October 2026.
    ServicesSplit,
}

impl Cmp08Layout {
    /// The layout of the statement for the quarter starting on `quarter_start`.
    pub fn for_quarter(quarter_start: Date) -> Cmp08Layout {
        if quarter_start >= SERVICES_SPLIT_FROM {
            Cmp08Layout::ServicesSplit
        } else {
            Cmp08Layout::Original
        }
    }
}

/// The category of a composition taxpayer, as the rows of the Rule 7 Table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompositionCategory {
    /// Sl.1: a manufacturer (other than of notified goods).
    Manufacturer,
    /// Sl.2: a supplier of Schedule II para 6(b) supplies (food or drink served as a service).
    ScheduleIIRestaurant,
    /// Sl.3: any other supplier under s.10(1) and (2).
    OtherSupplier,
    /// Sl.4: a person paying tax under s.10(2A).
    Section10_2A,
}

/// A quarter's outward turnover, as Rule 7 measures it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct CompositionTurnover {
    /// Turnover in the State or Union territory (taxable and exempt supplies).
    pub in_state: Paise,
    /// Of that, the turnover of taxable supplies.
    pub taxable_in_state: Paise,
}

/// The central tax for a quarter starting on `quarter_start` (Rule 7).
///
/// # Errors
/// [`GstError::Invalid`] when an amount is negative or the taxable part exceeds the whole.
pub fn cmp08_central_tax(
    category: CompositionCategory,
    turnover: CompositionTurnover,
    quarter_start: Date,
) -> Result<Outcome<Paise>, GstError> {
    if turnover.in_state.is_negative() || turnover.taxable_in_state.is_negative() {
        return Err(invalid("turnover cannot be negative"));
    }
    if turnover.taxable_in_state > turnover.in_state {
        return Err(invalid(
            "the turnover of taxable supplies is part of the turnover in the State",
        ));
    }
    let what = format!("the composition levy for the quarter from {quarter_start}");
    if quarter_start < RULE_7_FROM {
        return Ok(Outcome::unsupported(
            what,
            "the Rule 7 Table was substituted from 1 April 2020; the earlier one was not read",
        ));
    }
    // Rate as (numerator, denominator) of a fraction, and the turnover it applies to.
    let ((num, den), base) = match category {
        CompositionCategory::Manufacturer => ((5, 1000), turnover.in_state),
        CompositionCategory::ScheduleIIRestaurant => ((25, 1000), turnover.in_state),
        CompositionCategory::OtherSupplier => ((5, 1000), turnover.taxable_in_state),
        CompositionCategory::Section10_2A => ((3, 100), turnover.in_state),
    };
    let product = i128::from(base.get())
        .checked_mul(i128::from(num))
        .ok_or(GstError::Money(ledgerly_core::MoneyError::Overflow))?;
    if product % i128::from(den) != 0 {
        return Ok(Outcome::unsupported(
            what,
            format!(
                "{num}/{den} of Rs {} is not a whole number of paise, and Rule 7 gives no \
                 rounding",
                base.to_rupees()
            ),
        ));
    }
    let tax = i64::try_from(product / i128::from(den))
        .map_err(|_| GstError::Money(ledgerly_core::MoneyError::Overflow))?;
    Ok(Outcome::Value(Paise::new(tax)))
}

/// Validates a turnover: no negative amount, and the taxable part within the whole.
fn check_turnover(turnover: CompositionTurnover) -> Result<(), GstError> {
    if turnover.in_state.is_negative() || turnover.taxable_in_state.is_negative() {
        return Err(invalid("turnover cannot be negative"));
    }
    if turnover.taxable_in_state > turnover.in_state {
        return Err(invalid(
            "the turnover of taxable supplies is part of the turnover in the State",
        ));
    }
    Ok(())
}

/// `num/den` of `base`, rounded off to the nearest rupee as CGST Act s.170 has it: "if such
/// part is fifty paise or more, it shall be increased to one rupee and if such part is less than
/// fifty paise it shall be ignored" (taxinformation.cbic.gov.in, read 2026-11-28). The exact
/// amount is a fraction of a paisa at most, so the part is compared before any rounding to paise.
fn rounded_to_rupee(base: Paise, num: i64, den: i64) -> Result<Paise, GstError> {
    let overflow = || GstError::Money(ledgerly_core::MoneyError::Overflow);
    // rupees = floor(base * num / (den * 100) + 1/2) = floor((2 * base * num + den * 100) /
    // (2 * den * 100)), for a base that is not negative.
    let twice = i128::from(base.get())
        .checked_mul(i128::from(num))
        .and_then(|p| p.checked_mul(2))
        .ok_or_else(overflow)?;
    let unit = i128::from(den).checked_mul(100).ok_or_else(overflow)?;
    let rupees = twice
        .checked_add(unit)
        .and_then(|n| n.checked_div(unit.checked_mul(2)?))
        .ok_or_else(overflow)?;
    let paise = rupees.checked_mul(100).ok_or_else(overflow)?;
    Ok(Paise::new(i64::try_from(paise).map_err(|_| overflow())?))
}

/// The central tax for a quarter starting on `quarter_start` (Rule 7), rounded off to the
/// nearest rupee (CGST Act s.170). Unlike [`cmp08_central_tax`], a tax that is not a whole
/// number of paise is rounded rather than refused.
///
/// # Errors
/// [`GstError::Invalid`] when an amount is negative or the taxable part exceeds the whole.
pub fn cmp08_central_tax_payable(
    category: CompositionCategory,
    turnover: CompositionTurnover,
    quarter_start: Date,
) -> Result<Outcome<Paise>, GstError> {
    check_turnover(turnover)?;
    if quarter_start < RULE_7_FROM {
        return Ok(Outcome::unsupported(
            format!("the composition levy for the quarter from {quarter_start}"),
            "the Rule 7 Table was substituted from 1 April 2020; the earlier one was not read",
        ));
    }
    let ((num, den), base) = match category {
        CompositionCategory::Manufacturer => ((5, 1000), turnover.in_state),
        CompositionCategory::ScheduleIIRestaurant => ((25, 1000), turnover.in_state),
        CompositionCategory::OtherSupplier => ((5, 1000), turnover.taxable_in_state),
        CompositionCategory::Section10_2A => ((3, 100), turnover.in_state),
    };
    Ok(Outcome::Value(rounded_to_rupee(base, num, den)?))
}

/// What the Table's serial 4 (s.10(2A)) takes the three per cent of, in a State's own rule 7.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section10_2ABase {
    /// "the turnover of supplies of goods and services in the State or Union territory".
    AllSupplies,
    /// "the turnover of taxable supplies of goods and services in the State".
    TaxableSupplies,
}

/// A State or Union territory whose composition rate was read, with the day its Table is in
/// force and the source of each entry.
#[derive(Debug, Clone, Copy)]
struct StateRule {
    /// The GST state code.
    code: u8,
    /// The first day the Table below is in force, as far as the text read says.
    from: Date,
    /// The base of serial 4.
    section_10_2a: Section10_2ABase,
}

/// The States and Union territories whose composition rate was read, each with its source.
///
/// Serials 1 to 3 are the same in every entry below (half per cent of the turnover in the State
/// or Union territory for a manufacturer, two and a half per cent of it for a Schedule II para
/// 6(b) supplier, half per cent of the turnover of taxable supplies for any other supplier);
/// only the date and the base of serial 4 differ.
///
/// * Maharashtra (27): rule 7 of the Maharashtra GST Rules in the consolidated copy "as on
///   23.11.2023" (mahagst.gov.in, read 2026-11-28), its Table substituted w.e.f. 1 April 2020 by
///   Notification 50/2020; serial 4 is "turnover of taxable supplies".
/// * Gujarat (24): rule 7 of the Gujarat GST Rules "Amended as on the 1st January, 2022", Legal
///   Branch, Office of the Chief Commissioner of State Tax (gstcouncil.gov.in, file
///   `the_gujarat_goods_and_services_tax_rules_2017_amended_up_to_01-01-2022.pdf`, read
///   2026-12-20): the Table was substituted by notification GHN-58 dated 29 June 2020, No.
///   50/2020; the copy gives no effective date, so the Table is taken from the first quarter that
///   starts after that notification (1 July 2020). Serial 4 is "turnover of supplies of goods and
///   services in the State or Union territory".
/// * Telangana (36): "Updated TGST Rules, 2017" (tgct.gov.in, read 2026-12-20): the Table was
///   substituted by G.O.Ms No. 113 dated 21.10.2020 (Notification 50/2020-CT), "w.e.f. 01.04.2020";
///   serial 4 is "turnover of supplies of goods and services in the State or Union territory".
/// * Andaman and Nicobar Islands (35), a Union territory without a legislature: the UTGST Act
///   s.21 applies the CGST Act's provisions on the composition levy to Union territory tax, and
///   Notification 5/2017-Union Territory Tax para 2 (30 June 2017) applies the CGST Rules on
///   composition levy to the Union territory mutatis mutandis, so rule 7 of the CGST Rules is its
///   rule (read 2026-12-20; the copy of the notification was on a private site, the
///   Union Territory Tax notifications page of cbic-gst.gov.in lists it). The Table is that of
///   the CGST Rules from 1 April 2020.
///
/// Every other State and Union territory is not here, so its State tax is `Unsupported`.
const STATE_RULES: [StateRule; 4] = [
    StateRule {
        code: 27,
        from: RULE_7_FROM,
        section_10_2a: Section10_2ABase::TaxableSupplies,
    },
    StateRule {
        code: 24,
        from: date!(2020 - 07 - 01),
        section_10_2a: Section10_2ABase::AllSupplies,
    },
    StateRule {
        code: 36,
        from: RULE_7_FROM,
        section_10_2a: Section10_2ABase::AllSupplies,
    },
    StateRule {
        code: 35,
        from: RULE_7_FROM,
        section_10_2a: Section10_2ABase::AllSupplies,
    },
];

/// The State tax of a composition taxpayer registered in `state`, for a quarter starting on
/// `quarter_start`, rounded off to the nearest rupee (s.170 of the CGST Act, which the State
/// Acts mirror; the State Act's own section was not read).
///
/// Worked out for the States and Union territories in `STATE_RULES` (Maharashtra, Gujarat,
/// Telangana, Andaman and Nicobar Islands), each from its own rule 7 and from its own date; see
/// there for the sources. Every other State and Union territory is `Unsupported`, naming it.
///
/// # Errors
/// [`GstError::Invalid`] when an amount is negative or the taxable part exceeds the whole.
pub fn cmp08_state_tax_payable(
    state: StateCode,
    category: CompositionCategory,
    turnover: CompositionTurnover,
    quarter_start: Date,
) -> Result<Outcome<Paise>, GstError> {
    check_turnover(turnover)?;
    let what = format!(
        "State/UT tax under the composition levy in state {} for the quarter from {quarter_start}",
        state.get()
    );
    let Some(rule) = STATE_RULES.iter().find(|r| r.code == state.get()) else {
        return Ok(Outcome::unsupported(
            what,
            format!(
                "the composition rate of {} ({}) is not in the program yet, so its State tax \
                 is not worked out",
                state.name(),
                state.get()
            ),
        ));
    };
    if quarter_start < rule.from {
        return Ok(Outcome::unsupported(
            what,
            format!(
                "the composition rate of {} ({}) before {} is not in the program yet",
                state.name(),
                state.get(),
                rule.from
            ),
        ));
    }
    let section_10_2a_base = match rule.section_10_2a {
        Section10_2ABase::AllSupplies => turnover.in_state,
        Section10_2ABase::TaxableSupplies => turnover.taxable_in_state,
    };
    let ((num, den), base) = match category {
        CompositionCategory::Manufacturer => ((5, 1000), turnover.in_state),
        CompositionCategory::ScheduleIIRestaurant => ((25, 1000), turnover.in_state),
        CompositionCategory::OtherSupplier => ((5, 1000), turnover.taxable_in_state),
        CompositionCategory::Section10_2A => ((3, 100), section_10_2a_base),
    };
    Ok(Outcome::Value(rounded_to_rupee(base, num, den)?))
}

/// State or union territory tax under the composition levy: always `Unsupported`, because the
/// State GST Rules and the UTGST Rules were not read.
pub fn cmp08_state_tax(category: CompositionCategory) -> Outcome<Paise> {
    Outcome::unsupported(
        format!("state or union territory tax under the composition levy ({category:?})"),
        "Rule 7 of the CGST Rules sets the central tax only; the State GST and UTGST rules were \
         not read",
    )
}

/// The last day to furnish CMP-08 for the quarter ending on `quarter_end` (Rule 62(1)(i)).
pub fn cmp08_due(quarter_end: Date) -> Outcome<Date> {
    let what = format!("the CMP-08 due date for the quarter ending {quarter_end}");
    let ends_quarter = matches!(
        quarter_end.month(),
        Month::March | Month::June | Month::September | Month::December
    ) && quarter_end.next_day().is_some_and(|d| d.day() == 1);
    if !ends_quarter {
        return Outcome::unsupported(what, "the date is not the last day of a quarter");
    }
    if quarter_end < RULE_62_TEXT {
        return Outcome::unsupported(
            what,
            "Rule 62(1) was substituted on 23 April 2019; the earlier text was not read",
        );
    }
    match quarter_end
        .next_day()
        .and_then(|d| Date::from_calendar_date(d.year(), d.month(), 18).ok())
    {
        Some(due) => Outcome::Value(due),
        None => Outcome::unsupported(what, "the date is outside the supported calendar"),
    }
}

/// The last day to furnish GSTR-4 for the financial year ending on `year_end` (Rule 62(1)(ii)
/// and its proviso).
pub fn gstr4_due(year_end: Date) -> Outcome<Date> {
    let what = format!("the GSTR-4 due date for the financial year ending {year_end}");
    let fy = match FinancialYear::containing(year_end) {
        Ok(fy) if fy.end().is_ok_and(|end| end == year_end) => fy,
        Ok(_) | Err(_) => {
            return Outcome::unsupported(what, "the date is not the last day of a financial year");
        }
    };
    if year_end < RULE_62_TEXT {
        return Outcome::unsupported(
            what,
            "Rule 62(1) was substituted on 23 April 2019; the earlier text was not read",
        );
    }
    let (month, day) = if fy.start >= GSTR4_JUNE_FROM {
        (Month::June, 30)
    } else {
        (Month::April, 30)
    };
    match Date::from_calendar_date(year_end.year(), month, day) {
        Ok(due) => Outcome::Value(due),
        Err(_) => Outcome::unsupported(what, "the date is outside the supported calendar"),
    }
}

/// Amounts of one row of CMP-08 table 3, in the form's columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Cmp08Amounts {
    /// Value.
    pub value: Paise,
    /// Integrated tax.
    pub integrated: Paise,
    /// Central tax.
    pub central: Paise,
    /// State/UT tax.
    pub state_ut: Paise,
    /// Cess.
    pub cess: Paise,
}

/// Row 1 of CMP-08 table 3, "Outward supplies (including exempt supplies)", net of credit notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cmp08Outward {
    /// The bills of supply less the credit notes, exempt supplies included.
    pub value: Paise,
    /// Of that, the taxable supplies (the turnover of Rule 7 sl.3).
    pub taxable_value: Paise,
    /// Integrated tax: zero, every supply counted being intra-State.
    pub integrated: Paise,
    /// Central tax under Rule 7 for the category, rounded off to the nearest rupee
    /// ([`cmp08_central_tax_payable`]).
    pub central: Outcome<Paise>,
    /// State/UT tax, rounded off to the nearest rupee ([`cmp08_state_tax_payable`]).
    pub state_ut: Outcome<Paise>,
    /// Cess: nil, "no such cess shall be leviable on supplies made by a taxable person who has
    /// decided to opt for composition levy under section 10" (GST (Compensation to States) Act
    /// s.8(1) proviso, taxinformation.cbic.gov.in, read 2026-11-28).
    pub cess: Outcome<Paise>,
    /// The sales and credit notes counted, by id.
    pub vouchers: Vec<VoucherId>,
}

/// The working of FORM GST CMP-08 for one quarter. Rows 4 (interest) and 5 (tax and interest
/// paid) are not in it: the books record no interest working and no payment against a statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cmp08Working {
    /// The registration.
    pub gstin: Gstin,
    /// The quarter.
    pub quarter: Period,
    /// The days the figures are for: the quarter, or its part under composition when the company
    /// withdrew inside it (Rule 62(5)).
    pub covers: Period,
    /// The Rule 7 category the central tax is worked out for.
    pub category: CompositionCategory,
    /// Which table 3 the statement has.
    pub layout: Cmp08Layout,
    /// Row 1: every outward supply ([`Cmp08Layout::Original`]), or the supplies of goods
    /// ([`Cmp08Layout::ServicesSplit`]).
    pub outward: Outcome<Cmp08Outward>,
    /// Row 1(a), services other than through an ECO liable under s.9(5); `None` in the original
    /// layout. `Unsupported` when the quarter has a service line: the books do not record whether
    /// a sale went through an electronic commerce operator.
    pub services: Option<Outcome<Cmp08Amounts>>,
    /// Row 1(b), services through an ECO liable under s.9(5), on which no tax is paid
    /// (instruction 3C); `None` in the original layout.
    pub services_eco: Option<Outcome<Cmp08Amounts>>,
    /// Row 2, "Inward supplies attracting reverse charge including import of services".
    pub inward_reverse_charge: Outcome<Cmp08Amounts>,
    /// Row 3, "Tax payable (1+2)", or "(1+1(a)+2)" in the November 2026 layout.
    pub tax_payable: Outcome<Cmp08Amounts>,
    /// The last day to furnish the statement (Rule 62(1)(i)).
    pub due: Outcome<Date>,
}

/// Builds the CMP-08 working of `gstin` for the quarter starting on `quarter_start`, for a
/// composition taxpayer of `category` (the books do not record the category).
///
/// # Errors
/// * [`GstError::Invalid`] when `quarter_start` is not 1 April, 1 July, 1 October or 1 January.
/// * [`GstError::NotFound`] when the company has no registration with `gstin`, or a voucher
///   refers to a master that is not in the books.
/// * [`GstError::Pack`] from a malformed pack entry, [`GstError::Money`] on overflow.
pub fn build_cmp08(
    books: &Books,
    gstin: &Gstin,
    quarter_start: Date,
    category: CompositionCategory,
    pack: &RulePack,
) -> Result<Outcome<Cmp08Working>, GstError> {
    let none = Cancellations::new();
    build_cmp08_with_cancellations(books, gstin, quarter_start, category, pack, &none)
}

/// As [`build_cmp08`], with the recorded cancellations of the company's registrations: a GSTIN on
/// the same PAN stops the statement only on the days it is in force ([`crate::composition_option`]).
///
/// # Errors
/// As [`build_cmp08`].
pub fn build_cmp08_with_cancellations(
    books: &Books,
    gstin: &Gstin,
    quarter_start: Date,
    category: CompositionCategory,
    pack: &RulePack,
    cancelled: &Cancellations,
) -> Result<Outcome<Cmp08Working>, GstError> {
    let quarter = quarter_of(quarter_start)?;
    let company = &books.company;
    let registration = company
        .registrations
        .iter()
        .find(|r| r.gstin == *gstin)
        .ok_or_else(|| GstError::NotFound {
            what: "a GST registration of the company with the given GSTIN".to_owned(),
        })?;
    let what = "CMP-08 working";
    if !company.features.gst {
        return Ok(Outcome::unsupported(
            what,
            "GST is not enabled for this company; enable it in the company features",
        ));
    }
    let covers = match composition_part(registration, quarter) {
        Ok(part) => part,
        Err(reason) => return Ok(Outcome::unsupported(what, reason)),
    };
    if registration.effective_from > quarter.from() {
        return Ok(Outcome::unsupported(
            what,
            format!(
                "the registration is effective from {}, inside or after the quarter from {}; a part quarter is not worked out",
                registration.effective_from,
                quarter.from()
            ),
        ));
    }
    if let Some(reason) =
        crate::composition_option::not_all_opted(company, gstin, covers, cancelled)
    {
        return Ok(Outcome::unsupported(what, reason));
    }
    // The turnover "in State" is that of this registration only (CGST Act s.10(1) and s.25(4)).
    let view = match books_for_return(books, gstin, covers, what)? {
        Outcome::Value(view) => view,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let books = view.as_ref();
    let layout = Cmp08Layout::for_quarter(quarter.from());
    let (outward, services) = outward_rows(books, covers, category, registration.state, layout)?;
    let services_eco = match layout {
        Cmp08Layout::Original => None,
        Cmp08Layout::ServicesSplit => Some(services.clone().map_or_else(
            || Outcome::Value(Cmp08Amounts::default()),
            |row| match row {
                Outcome::Value(_) => Outcome::Value(Cmp08Amounts::default()),
                Outcome::Unsupported(u) => Outcome::Unsupported(u),
            },
        )),
    };
    let inward_reverse_charge =
        match crate::gstr3b::composition_reverse_charge_nil(books, covers, pack)? {
            Outcome::Value(()) => Outcome::Value(Cmp08Amounts::default()),
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
        };
    let tax_payable = tax_payable(&outward, services.as_ref(), &inward_reverse_charge)?;
    Ok(Outcome::Value(Cmp08Working {
        gstin: gstin.clone(),
        quarter,
        covers,
        category,
        layout,
        outward,
        services,
        services_eco,
        inward_reverse_charge,
        tax_payable,
        due: cmp08_due(quarter.to()),
    }))
}

/// The calendar quarter starting on `start`.
///
/// # Errors
/// [`GstError::Invalid`] when `start` is not the first day of a quarter.
pub fn quarter_of(start: Date) -> Result<Period, GstError> {
    let starts = matches!(
        start.month(),
        Month::January | Month::April | Month::July | Month::October
    ) && start.day() == 1;
    let end = start
        .replace_day(1)
        .ok()
        .and_then(|d| d.checked_add(time::Duration::days(95)))
        .and_then(|d| d.replace_day(1).ok())
        .and_then(Date::previous_day);
    match (starts, end) {
        (true, Some(end)) => Period::new(start, end).map_err(|e| GstError::Invalid {
            field: "quarter".to_owned(),
            reason: e.to_string(),
        }),
        (true, None) | (false, _) => Err(GstError::Invalid {
            field: "quarter".to_owned(),
            reason: format!("{start} is not the first day of a quarter"),
        }),
    }
}

/// Row 1 and, in the November 2026 layout, row 1(a): the bills of supply whose time of supply
/// is in the quarter, less the credit notes.
type OutwardRows = (Outcome<Cmp08Outward>, Option<Outcome<Cmp08Amounts>>);

fn outward_rows(
    books: &Books,
    quarter: Period,
    category: CompositionCategory,
    state: StateCode,
    layout: Cmp08Layout,
) -> Result<OutwardRows, GstError> {
    let services_row = |o: Outcome<Cmp08Amounts>| match layout {
        Cmp08Layout::Original => None,
        Cmp08Layout::ServicesSplit => Some(o),
    };
    let row = outward_row(books, quarter, category, state, layout)?;
    match row {
        Outcome::Value((row, 0)) => Ok((
            Outcome::Value(row),
            services_row(Outcome::Value(Cmp08Amounts::default())),
        )),
        Outcome::Value((_, services)) => {
            let reason = format!(
                "the quarter's bills of supply carry Rs {} of services; row 1(a) \
                 excludes and row 1(b) holds supplies of services through an electronic \
                 commerce operator liable under section 9(5), and the books do not record whether \
                 a sale went through one",
                Paise::new(services).to_rupees()
            );
            Ok((
                Outcome::unsupported("CMP-08 row 1", format!("row 1 is goods only: {reason}")),
                services_row(Outcome::unsupported("CMP-08 row 1(a)", reason)),
            ))
        }
        Outcome::Unsupported(u) => Ok((
            Outcome::Unsupported(u.clone()),
            services_row(Outcome::Unsupported(u)),
        )),
    }
}

/// Row 1 as one total, with the services in it (always counted in the original layout).
fn outward_row(
    books: &Books,
    quarter: Period,
    category: CompositionCategory,
    state: StateCode,
    layout: Cmp08Layout,
) -> Result<Outcome<(Cmp08Outward, i64)>, GstError> {
    let masters = &books.masters;
    let mut value: i64 = 0;
    let mut taxable: i64 = 0;
    let mut services: i64 = 0;
    let mut vouchers = Vec::new();
    for v in books.vouchers.values() {
        match v.status {
            VoucherStatus::Optional | VoucherStatus::Cancelled => continue,
            VoucherStatus::Regular | VoucherStatus::PostDated => {}
        }
        let base = masters
            .voucher_types
            .get(&v.type_id)
            .ok_or_else(|| GstError::NotFound {
                what: format!("voucher type {}", v.type_id.0),
            })?
            .base;
        let sign = match outward_sign(v, base, quarter, masters)? {
            Outcome::Value(Some(sign)) => sign,
            Outcome::Value(None) => continue,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let touches = quarter.contains(v.date)
            || v.rare.supply_date.is_some_and(|d| quarter.contains(d))
            || v.rare.payment_date.is_some_and(|d| quarter.contains(d));
        if !touches {
            continue;
        }
        let bill = match bill_of_supply_value(v, masters, &books.company)? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if !quarter.contains(bill.time_of_supply) {
            continue;
        }
        if let Some(reason) = held_back(books, v) {
            return Ok(Outcome::unsupported("CMP-08 row 1", reason));
        }
        services = match split_services(v, &bill, layout, services, sign)? {
            Outcome::Value(total) => total,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        value = signed_add(value, bill.value.get(), sign)?;
        taxable = signed_add(taxable, bill.taxable_value.get(), sign)?;
        vouchers.push(v.id);
    }
    if value < 0 || taxable < 0 {
        return Ok(Outcome::unsupported(
            "CMP-08 row 1",
            "credit notes take the quarter's turnover below zero; instruction 4 has a negative total carried forward to the next tax period, which needs the earlier quarters' statements",
        ));
    }
    let turnover = CompositionTurnover {
        in_state: Paise::new(value),
        taxable_in_state: Paise::new(taxable),
    };
    if turnover.taxable_in_state > turnover.in_state {
        return Ok(Outcome::unsupported(
            "CMP-08 row 1",
            "credit notes on exempt supplies exceed them, so the taxable turnover is more than the whole",
        ));
    }
    Ok(Outcome::Value((
        Cmp08Outward {
            value: turnover.in_state,
            taxable_value: turnover.taxable_in_state,
            integrated: Paise::ZERO,
            central: cmp08_central_tax_payable(category, turnover, quarter.from())?,
            state_ut: cmp08_state_tax_payable(state, category, turnover, quarter.from())?,
            cess: Outcome::Value(Paise::ZERO),
            vouchers,
        },
        services,
    )))
}

/// Why a voucher of the quarter cannot be counted yet: it is post-dated, or it rests on a supply or
/// an advance of the time the registration was regular.
fn held_back(books: &Books, v: &Voucher) -> Option<String> {
    let name = voucher_label(v);
    if v.status == VoucherStatus::PostDated {
        return Some(format!(
            "{name} is post-dated, so it is not yet in the books' figures"
        ));
    }
    note_across_change(books, v)
        .or_else(|| sale_against_regular_advance(books, v))
        .map(|reason| format!("{name}: {reason}"))
}

/// The running total of services in the November 2026 layout, with this bill's added; the
/// original layout counts none. `Unsupported` for a line with no HSN or SAC code there.
fn split_services(
    v: &Voucher,
    bill: &crate::compute::BillOfSupplyValue,
    layout: Cmp08Layout,
    services: i64,
    sign: i64,
) -> Result<Outcome<i64>, GstError> {
    match layout {
        Cmp08Layout::Original => Ok(Outcome::Value(services)),
        Cmp08Layout::ServicesSplit => {
            if bill.uncoded_value > Paise::ZERO {
                return Ok(Outcome::unsupported(
                    "CMP-08 row 1",
                    format!(
                        "{} has a line with no HSN or SAC code; from \
                         October 2026 row 1 is goods and row 1(a) services",
                        voucher_label(v)
                    ),
                ));
            }
            Ok(Outcome::Value(signed_add(
                services,
                bill.services_value.get(),
                sign,
            )?))
        }
    }
}

/// How a voucher of `base` counts in row 1: +1 for a sale, -1 for a credit note, `None` for a
/// voucher that is not in it, `Unsupported` for a receipt in the quarter carrying an advance.
fn outward_sign(
    v: &Voucher,
    base: BaseVoucherKind,
    quarter: Period,
    masters: &Masters,
) -> Result<Outcome<Option<i64>>, GstError> {
    // A voucher of another kind that posts a sale would leave row 1 short (round s110).
    if quarter.contains(v.date)
        && let Some(reason) = stray_outward(v, base, masters)?
    {
        return Ok(Outcome::unsupported(
            "CMP-08 row 1",
            format!("{}: {reason}", voucher_label(v)),
        ));
    }
    Ok(match base {
        BaseVoucherKind::Sales => Outcome::Value(Some(1)),
        BaseVoucherKind::CreditNote => Outcome::Value(Some(-1)),
        // A debit note raised on a customer would add to row 1; no source read says how, so a
        // quarter that holds one is refused (round s105).
        BaseVoucherKind::DebitNote if v.rare.customer_debit_note && quarter.contains(v.date) => {
            Outcome::unsupported(
                "CMP-08 row 1",
                format!(
                    "{} is a debit note raised on a customer; how it adds to the outward supplies of a composition taxpayer is not decided",
                    voucher_label(v)
                ),
            )
        }
        BaseVoucherKind::Receipt => {
            let advance = v
                .ledger_lines
                .iter()
                .flat_map(|l| l.bills.iter())
                .any(|b| b.kind == BillRefKind::Advance);
            if advance && quarter.contains(v.date) {
                return Ok(Outcome::unsupported(
                    "CMP-08 row 1",
                    format!(
                        "{} carries an advance; instruction 2 reports advances against the liability, and tax on advances is not worked out",
                        voucher_label(v)
                    ),
                ));
            }
            Outcome::Value(None)
        }
        BaseVoucherKind::Purchase
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => Outcome::Value(None),
    })
}

fn signed_add(total: i64, amount: i64, sign: i64) -> Result<i64, GstError> {
    amount
        .checked_mul(sign)
        .and_then(|a| total.checked_add(a))
        .ok_or(GstError::Money(ledgerly_core::MoneyError::Overflow))
}

/// Row 3, rows 1 + 1(a) + 2 in every column, given only when every column of each is a value.
/// Rows 1 and 1(a) are already rounded to the rupee and row 2 is nil or `Unsupported`, so the
/// sum is in whole rupees and the order of rounding and adding never matters.
fn tax_payable(
    outward: &Outcome<Cmp08Outward>,
    services: Option<&Outcome<Cmp08Amounts>>,
    inward: &Outcome<Cmp08Amounts>,
) -> Result<Outcome<Cmp08Amounts>, GstError> {
    let row_1 = match outward {
        Outcome::Value(row) => row,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u.clone())),
    };
    let row_1a = match services {
        None => Cmp08Amounts::default(),
        Some(Outcome::Value(row)) => *row,
        Some(Outcome::Unsupported(u)) => return Ok(Outcome::Unsupported(u.clone())),
    };
    let row_2 = match inward {
        Outcome::Value(row) => row,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u.clone())),
    };
    let (central, state_ut, cess) = match (&row_1.central, &row_1.state_ut, &row_1.cess) {
        (Outcome::Value(central), Outcome::Value(state_ut), Outcome::Value(cess)) => {
            (*central, *state_ut, *cess)
        }
        (Outcome::Unsupported(u), _, _)
        | (_, Outcome::Unsupported(u), _)
        | (_, _, Outcome::Unsupported(u)) => {
            return Ok(Outcome::unsupported(
                "CMP-08 row 3",
                format!("row 1 is not complete: {}: {}", u.what, u.reason),
            ));
        }
    };
    let sum = |a: Paise, b: Paise, c: Paise| a.checked_add(b).and_then(|ab| ab.checked_add(c));
    Ok(Outcome::Value(Cmp08Amounts {
        value: sum(row_1.value, row_1a.value, row_2.value)?,
        integrated: sum(row_1.integrated, row_1a.integrated, row_2.integrated)?,
        central: sum(central, row_1a.central, row_2.central)?,
        state_ut: sum(state_ut, row_1a.state_ut, row_2.state_ut)?,
        cess: sum(cess, row_1a.cess, row_2.cess)?,
    }))
}

fn invalid(reason: &str) -> GstError {
    GstError::Invalid {
        field: "composition turnover".to_owned(),
        reason: reason.to_owned(),
    }
}
