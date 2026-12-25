//! Effective-dated TDS and TCS rule versions, each citing its source.
//!
//! Financial year 2023-24 (round s60): each section as it stood in 2023 on
//! wm.incometaxindia.gov.in, read 2026-12-08; the citations name each page.
//!
//! Sources, all read 2026-11-29:
//! * Income-tax Act 1961, as amended, at <https://incometaxindia.gov.in/income-tax-act>:
//!   ss.194C, 194H, 194J, 206AA, 206C and 206CC, with the footnotes giving each amendment's
//!   start date (Finance (No. 2) Act 2024, Act 15 of 2024; Finance Act 2025, Act 7 of 2025).
//! * Income-tax Act 2025, as amended by the Finance Act 2026 (Act No. 4 of 2026), at
//!   <https://incometaxindia.gov.in/income-tax-act-2025>: s.393(1) Table, s.394(1) Table,
//!   s.397(2)(b) and s.402.

use ledgerly_core::{Date, Decimal, Outcome, Paise, Rate};
use serde::Serialize;
use time::macros::date;

use crate::nature::{DeducteeType, TcsNature, TdsNature};
use crate::regime::{Regime, regime_for};

/// One version of the TDS rule for a nature of payment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TdsRule {
    /// The nature it applies to.
    pub nature: TdsNature,
    /// The Act.
    pub regime: Regime,
    /// The provision, as the return and the user know it (for example `194C`).
    pub section: &'static str,
    /// Where the figures come from.
    pub citation: &'static str,
    /// First day this version applies.
    pub from: Date,
    /// Last day this version applies (`None`: still in force).
    pub to: Option<Date>,
    /// Rate when the deductee is an individual or HUF.
    pub rate_individual_huf: Rate,
    /// Rate for every other deductee.
    pub rate_other: Rate,
    /// No deduction on one sum that does not exceed this (`None`: no single-sum limit).
    pub single_limit: Option<Paise>,
    /// No deduction while the year's sums do not exceed this (`None`: no threshold); the month's
    /// sums for a nature [`TdsNature::limited_by_month`].
    pub aggregate_limit: Option<Paise>,
    /// The least rate when the deductee has not furnished a PAN (1961 s.206AA(1)(iii); 2025
    /// s.397(2)(b)(i)(C)).
    pub no_pan_rate: Rate,
    /// Another nature whose sums the law may count with this one's for the threshold. When the
    /// two together cross it but neither alone does, the deduction is unsupported.
    pub shares_threshold_with: Option<TdsNature>,
    /// Which payers deduct.
    pub payer: PayerRule,
    /// The part of the sum the rate is applied to.
    pub base: TaxBase,
}

/// The part of the year's sums the rate is applied to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TaxBase {
    /// The whole sum, once a limit is crossed (earlier sums of the year caught up).
    WholeSum,
    /// Only what the year's sums exceed this by; earlier sums are not caught up.
    ExcessOver(Paise),
}

/// Which payers deduct under a rule version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PayerRule {
    /// Every payer other than an individual or HUF within the turnover limit, which does not
    /// deduct.
    SpecifiedPerson,
    /// Only a buyer: a company whose turnover from business exceeded ten crore rupees in the
    /// preceding year ([`crate::TdsInput::buyer`]).
    Buyer,
    /// Every payer; an individual or HUF within the turnover limit deducts too, under its own
    /// limit.
    AnyPerson {
        /// The year's limit for an individual or HUF within the turnover limit.
        within_limit: WithinLimit,
    },
    /// As [`PayerRule::SpecifiedPerson`], with the limits and provision of a payer that is a
    /// bank, a co-operative bank or a post office ([`crate::TdsInput::bank_payer`]).
    Interest(BankInterest),
}

/// The limits and provisions for interest paid by a bank, a co-operative bank or a post office.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BankInterest {
    /// The year's limit when the payee is a senior citizen.
    pub senior_limit: Paise,
    /// The provision when the payee is a senior citizen.
    pub senior_section: &'static str,
    /// The year's limit for any other payee.
    pub other_limit: Paise,
    /// The provision for any other payee.
    pub other_section: &'static str,
}

/// The year's limit for an individual or HUF within the turnover limit, under
/// [`PayerRule::AnyPerson`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum WithinLimit {
    /// No deduction while the year's sums do not exceed this.
    Aggregate(Paise),
    /// No deduction while the sums do not exceed this; above it another provision's own scheme
    /// applies, which is not worked, and the working is refused with this reason.
    RefusedAbove(Paise, &'static str),
    /// The Act's text does not settle the limit; the working is refused with this reason.
    Unsettled(&'static str),
}

impl TdsRule {
    /// The rate for a deductee with a PAN.
    pub fn rate_for(&self, deductee: DeducteeType) -> Rate {
        match deductee {
            DeducteeType::IndividualHuf => self.rate_individual_huf,
            DeducteeType::Company | DeducteeType::Firm | DeducteeType::Other => self.rate_other,
        }
    }

    /// Whether this version applies on `date`.
    pub fn applies_on(&self, date: Date) -> bool {
        date >= self.from && self.to.is_none_or(|to| date <= to)
    }
}

/// One version of the TCS rule for a nature of goods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TcsRule {
    /// The nature it applies to.
    pub nature: TcsNature,
    /// The Act.
    pub regime: Regime,
    /// The provision (for example `206C(1)(vi)`).
    pub section: &'static str,
    /// Where the figures come from.
    pub citation: &'static str,
    /// First day this version applies.
    pub from: Date,
    /// Last day this version applies (`None`: still in force).
    pub to: Option<Date>,
    /// The rate.
    pub rate: Rate,
}

impl TcsRule {
    /// Whether this version applies on `date`.
    pub fn applies_on(&self, date: Date) -> bool {
        date >= self.from && self.to.is_none_or(|to| date <= to)
    }
}

fn pct(units: i64, scale: u32) -> Rate {
    Rate(Decimal::new(units, scale))
}

fn rupees(r: i64) -> Paise {
    Paise::new(r * 100)
}

const LAST_1961: Date = date!(2026 - 03 - 31);
const FY24_START: Date = date!(2024 - 04 - 01);
const FY25_START: Date = date!(2025 - 04 - 01);

// Financial year 2023-24 (round s60): the Income-tax Act 1961 as it stood in 2023, each section's
// "Year 2023" text on wm.incometaxindia.gov.in, read 2026-12-08 in the browser pane.
const FY23_START: Date = date!(2023 - 04 - 01);
const FY23_END: Date = date!(2024 - 03 - 31);
const C23_194C: &str = "Income-tax Act 1961 s.194C as in 2023 (wm.incometaxindia.gov.in/w/\
     section-194c-51, read 2026-12-08): (1) 1% individual/HUF, 2% others; (5) and its proviso: no \
     deduction on a sum not above Rs 30,000 unless the year's sums exceed Rs 1,00,000; s.206AA(1) \
     (section-206aa-13): 20% without PAN.";
const C23_194H: &str = "Income-tax Act 1961 s.194H as in 2023 (wm.incometaxindia.gov.in/w/\
     section-194h-31, read 2026-12-08): five per cent; proviso: no deduction while the year's sums \
     do not exceed Rs 15,000; s.206AA(1) (section-206aa-13): 20% without PAN.";
const C23_194J: &str = "Income-tax Act 1961 s.194J(1) as in 2023 (wm.incometaxindia.gov.in/w/\
     section-194j-27, read 2026-12-08): two per cent on fees for technical services, ten per cent \
     in other cases; proviso (B): Rs 30,000 a year for each clause; s.206AA(1) \
     (section-206aa-13): 20% without PAN.";
const C23_194J_BA: &str = "Income-tax Act 1961 s.194J(1)(ba) as in 2023 \
     (wm.incometaxindia.gov.in/w/section-194j-27, read 2026-12-08): ten per cent on remuneration, \
     fees or commission to a director other than salary; proviso (B) sets no limit for it; \
     s.206AA(1) (section-206aa-13): 20% without PAN.";
const C23_194R: &str = "Income-tax Act 1961 s.194R(1) as in 2023 (wm.incometaxindia.gov.in/w/\
     section-194r-1, read 2026-12-08): ten per cent of the value or aggregate of value; second \
     proviso: not where the year's value does not exceed Rs 20,000; third proviso: not for an \
     individual or HUF within the turnover limit; s.206AA(1) (section-206aa-13): 20% without PAN.";
const C23_194S: &str = "Income-tax Act 1961 s.194S as in 2023 (wm.incometaxindia.gov.in/w/\
     section-194s-1, read 2026-12-08): (1) one per cent of the sum; (3) none where the year's \
     consideration does not exceed Rs 50,000 when payable by a specified person or Rs 10,000 when \
     payable by any other person; s.206AA(1) (section-206aa-13): 20% without PAN.";
const C23_194Q: &str = "Income-tax Act 1961 s.194Q(1) as in 2023 (wm.incometaxindia.gov.in/w/\
     section-194q-2, read 2026-12-08): a buyer (turnover above ten crore rupees in the preceding \
     year) deducts 0.1 per cent of the sum exceeding fifty lakh rupees; s.206AA(1) second proviso \
     (section-206aa-13): 5% without PAN.";
const C23_194A: &str = "Income-tax Act 1961 s.194A as amended by the Finance Act 2023 \
     (incometaxindia.gov.in/income-tax-act, read 2026-12-06): (1) rates in force; (3)(i): no \
     deduction while the year's interest does not exceed Rs 40,000 where the payer is a banking \
     company, co-operative bank or post office (Rs 50,000 for a senior citizen) and Rs 5,000 in \
     any other case; s.206AA(1) (section-206aa-13): 20% without PAN. Rates in force for 2023-24: \
     Finance Act 2023 First Schedule Part II items 1(a)(i) and 2(a)(i): 10% \
     (incometaxindia.gov.in/finance-acts, read 2026-12-06).";

const C194C: &str = "Income-tax Act 1961 s.194C(1): 1% individual/HUF, 2% others; s.194C(5) and \
     its proviso: no deduction on a sum not above Rs 30,000 unless the year's sums exceed \
     Rs 1,00,000; s.206AA(1)(iii): 20% without PAN (incometaxindia.gov.in/income-tax-act, read \
     2026-11-29).";
const C194H_5: &str = "Income-tax Act 1961 s.194H: 5% (\"five\" until Act 15 of 2024 substituted \
     \"two\" from 1-10-2024); proviso: no deduction while the year's sums do not exceed \
     Rs 15,000 (\"fifteen\" until Act 7 of 2025 from 1-4-2025); s.206AA: 20% without PAN \
     (incometaxindia.gov.in/income-tax-act, read 2026-11-29).";
const C194H_2_15: &str = "Income-tax Act 1961 s.194H: 2% (substituted for 5% by Act 15 of 2024 \
     w.e.f. 1-10-2024); proviso: Rs 15,000 a year (\"fifteen\" until Act 7 of 2025 from \
     1-4-2025); s.206AA: 20% without PAN (incometaxindia.gov.in/income-tax-act, read \
     2026-11-29).";
const C194H_2_20: &str = "Income-tax Act 1961 s.194H: 2%; proviso: Rs 20,000 a year \
     (substituted for Rs 15,000 by Act 7 of 2025 w.e.f. 1-4-2025); s.206AA: 20% without PAN \
     (incometaxindia.gov.in/income-tax-act, read 2026-11-29).";
const C194J_30: &str = "Income-tax Act 1961 s.194J(1): 2% fees for technical services, 10% \
     others; proviso (B): Rs 30,000 a year for each clause (\"thirty\" until Act 7 of 2025 from \
     1-4-2025); s.206AA: 20% without PAN (incometaxindia.gov.in/income-tax-act, read \
     2026-11-29).";
const C194J_50: &str = "Income-tax Act 1961 s.194J(1): 2% fees for technical services, 10% \
     others; proviso (B): Rs 50,000 a year for each clause (substituted for Rs 30,000 by Act 7 \
     of 2025 w.e.f. 1-4-2025); s.206AA: 20% without PAN (incometaxindia.gov.in/income-tax-act, \
     read 2026-11-29).";
const C194J_BA: &str = "Income-tax Act 1961 s.194J(1)(ba): 10% on remuneration, fees or \
     commission to a director, other than salary; the proviso's limit does not apply to it; \
     s.206AA: 20% without PAN (incometaxindia.gov.in/income-tax-act, read 2026-11-29).";
const C393_6I: &str = "Income-tax Act 2025 s.393(1) Table Sl. 6(i): 1% individual/HUF, 2% \
     others; Rs 30,000 for one sum, Rs 1,00,000 for the year's sums; s.397(2)(b)(i): 20% \
     without PAN (incometaxindia.gov.in/income-tax-act-2025, as amended by Finance Act 2026, \
     read 2026-11-29).";
const C393_1II: &str = "Income-tax Act 2025 s.393(1) Table Sl. 1(ii): 2% on commission or \
     brokerage; Rs 20,000; s.397(2)(b)(i): 20% without PAN \
     (incometaxindia.gov.in/income-tax-act-2025, read 2026-11-29).";
const C393_6III: &str = "Income-tax Act 2025 s.393(1) Table Sl. 6(iii): 2% fees for technical \
     services, 10% others; Rs 50,000 for items (a), (b), (d) and (e); s.397(2)(b)(i): 20% \
     without PAN (incometaxindia.gov.in/income-tax-act-2025, read 2026-11-29).";
const C393_6III_C: &str = "Income-tax Act 2025 s.393(1) Table Sl. 6(iii)(c): 10% on \
     remuneration, fees or commission to a director; threshold Nil; s.397(2)(b)(i): 20% \
     without PAN (incometaxindia.gov.in/income-tax-act-2025, read 2026-11-29).";

const C194R: &str = "Income-tax Act 1961 s.194R(1): ten per cent of the value or aggregate of \
     value of the benefit or perquisite; second proviso: not where the year's value does not \
     exceed Rs 20,000; third proviso: not for an individual or HUF within the turnover limit; \
     s.206AA: 20% without PAN (incometaxindia.gov.in/income-tax-act, read 2026-11-30).";
const C393_8IV: &str = "Income-tax Act 2025 s.393(1) Table Sl. 8(iv): specified person; 10% of \
     value or aggregate of values of the benefit or perquisite; threshold Rs 20,000; \
     s.397(2)(b)(i): 20% without PAN (incometaxindia.gov.in/income-tax-act-2025, read \
     2026-11-30).";

const C194S: &str = "Income-tax Act 1961 s.194S(1): one per cent of the sum; (3): none where \
     the year's consideration does not exceed Rs 50,000 when payable by a specified person (an \
     individual or HUF within the turnover limit) or Rs 10,000 when payable by any other \
     person; s.206AA: 20% without PAN (incometaxindia.gov.in/income-tax-act, read 2026-11-30).";
const C393_8VI: &str = "Income-tax Act 2025 s.393(1) Table Sl. 8(vi): any person; 1%; s.393(4) \
     Table Sl. 12(b): none where the year's value does not exceed Rs 10,000 for a payer other \
     than in (a); s.397(2)(b)(i): 20% without PAN (incometaxindia.gov.in/income-tax-act-2025, \
     read 2026-11-30).";
const VDA_2025_WITHIN_LIMIT: &str = "Section 393(4) Table Sl. 12(a) gives Rs 50,000 for an \
     individual or HUF within the turnover limit and with no business income, listing the two \
     without saying whether both are needed; a business within the limit may be under Rs 50,000 \
     or Rs 10,000, so the tax is not worked out.";

const C194Q: &str = "Income-tax Act 1961 s.194Q(1): a buyer (turnover above ten crore rupees in \
     the preceding year) paying a resident seller for goods above fifty lakh rupees in the year \
     deducts 0.1 per cent of the sum exceeding fifty lakh rupees; s.206AA second proviso: 5% \
     without PAN (incometaxindia.gov.in/income-tax-act, read 2026-11-30).";
const C393_8II: &str = "Income-tax Act 2025 s.393(1) Table Sl. 8(ii): any person, being a buyer \
     (s.402(6)); 0.1%; Note 1(b): on the sum exceeding fifty lakh rupees; s.397(2)(b)(i)(C): 5% \
     without PAN for Sl. 8(ii) (incometaxindia.gov.in/income-tax-act-2025, read 2026-11-30).";

const C393_2II: &str = "Income-tax Act 2025 s.393(1) Table Sl. 2(ii): rent paid by a specified \
     person, 2% for machinery, plant or equipment (D(a)) and 10% for land, a building, furniture \
     or fittings (D(b)), on the entire amount where it exceeds Rs 50,000 for a month or part of a \
     month; a voucher is taken as rent of the month of its date; s.397(2)(b)(i): 20% without PAN \
     (Act as enacted, resource.cdn.icai.org/87647dtc-aps2139-inceome-tax-act-2025.pdf, and as \
     amended by the Finance Act 2026, resource.cdn.icai.org/94601bos-aps5939-ch13.pdf, 13.22 and \
     13.23, read 2026-12-21).";
const C194I_FY25: &str = "Income-tax Act 1961 s.194-I: 2% on rent of machinery, plant or equipment \
     (clause (a)) and 10% on rent of land, a building, furniture or fittings (clause (b)); proviso \
     as substituted by Act 7 of 2025 w.e.f. 1-4-2025: no deduction where the rent credited or paid \
     for a month or part of a month does not exceed Rs 50,000; not for an individual or HUF within \
     the turnover limit; a voucher is taken as rent of the month of its date; s.206AA: 20% without \
     PAN (as ICAI sets the section out for 2025-26, resource.cdn.icai.org/\
     88894bos-aps2299-m3-ch13.pdf, 13.3.14, read 2026-12-25).";
const RENT_WITHIN_LIMIT_1961: &str = "An individual or HUF within the turnover limit deducts on \
     rent of land or a building above Rs 50,000 a month under section 194-IB: once, on the last \
     month's rent of the year or of the tenancy, for all its months. That is not worked out here.";
const RENT_WITHIN_LIMIT: &str = "An individual or HUF within the turnover limit deducts on rent of \
     land or a building above Rs 50,000 a month under section 393(1) Table Sl. 2(i): once, on the \
     last month's rent of the tax year or of the tenancy, for all its months. That is not worked \
     out here.";

/// The provision of interest other than interest on securities, Income-tax Act 1961.
pub(crate) const S194A: &str = "194A";
/// Interest by a bank, co-operative bank or post office to a senior citizen, 2025 Act.
pub(crate) const S393_5II_SENIOR: &str = "393(1) Sl. 5(ii) D(a)";
/// Interest by a bank, co-operative bank or post office to any other payee, 2025 Act.
pub(crate) const S393_5II_OTHER: &str = "393(1) Sl. 5(ii) D(b)";
/// Interest by any other specified person, 2025 Act.
pub(crate) const S393_5III: &str = "393(1) Sl. 5(iii)";

const C194A_FY24: &str = "Income-tax Act 1961 s.194A(1): rates in force; s.194A(3)(i) before \
     its substitution by Act No. 7 of 2025 w.e.f. 1-4-2025: no deduction while the year's \
     interest does not exceed Rs 40,000 where the payer is a banking company, co-operative bank \
     or post office (Rs 50,000 where the payee is a senior citizen, a resident sixty or more at \
     any time in the year) and Rs 5,000 in any other case; s.206AA: 20% without PAN \
     (incometaxindia.gov.in/income-tax-act, read 2026-11-30). Rates in force for 2024-25: \
     Finance Act 2024 (No. 1) s.2(b)(i) and Finance (No. 2) Act 2024, First Schedule Part II \
     items 1(a)(i) and 2(a)(i): 10% for a resident other than a company and for a domestic \
     company (incometaxindia.gov.in/finance-acts, read 2026-11-30).";
const C194A_FY25: &str = "Income-tax Act 1961 s.194A(1): rates in force; s.194A(3)(i) as \
     substituted by Act No. 7 of 2025 w.e.f. 1-4-2025: no deduction while the year's interest \
     does not exceed Rs 50,000 where the payer is a banking company, co-operative bank or post \
     office (Rs 1,00,000 where the payee is a senior citizen) and Rs 10,000 in any other case; \
     s.206AA: 20% without PAN (incometaxindia.gov.in/income-tax-act, read 2026-11-30). Rates in \
     force for 2025-26: Finance Act 2025 First Schedule Part II items 1(a)(i) and 2(a)(i): 10% \
     (incometaxindia.gov.in/finance-acts, read 2026-11-30).";
const C393_5III: &str = "Income-tax Act 2025 s.393(1) Table Sl. 5(iii): interest other than \
     interest on securities, specified person other than a bank, co-operative bank or post office, \
     threshold Rs 10,000; Sl. 5(ii): a banking company, co-operative society engaged in banking \
     or post office, threshold D(a) Rs 1,00,000 for a senior citizen and D(b) Rs 50,000 in any \
     other case; rate: rates in force; s.397(2)(b)(i): 20% without PAN \
     (incometaxindia.gov.in/income-tax-act-2025, read 2026-11-30). Rates in force: Finance Act \
     2026 First Schedule Part II, items 1(a)(i) and 2(a)(i): 10% for a resident other than a \
     company and for a domestic company (incometaxindia.gov.in/finance-acts, read 2026-11-30).";

/// Every TDS rule version Ledgerly has, oldest first within each nature.
#[allow(clippy::too_many_lines, reason = "a table of rule versions")]
pub fn tds_rules() -> Vec<TdsRule> {
    use Regime::{Act1961, Act2025};
    use TdsNature::{
        Commission, Contractor, DirectorRemuneration, Interest, Perquisite, ProfessionalFees,
        PurchaseOfGoods, RentLandBuilding, RentMachinery, TechnicalFees, VirtualDigitalAsset,
    };
    let twenty = pct(20, 0);
    let rule = |nature,
                regime,
                section,
                citation,
                from,
                to,
                ind: Rate,
                other: Rate,
                single,
                aggregate,
                shares| TdsRule {
        nature,
        regime,
        section,
        citation,
        from,
        to,
        rate_individual_huf: ind,
        rate_other: other,
        single_limit: single,
        aggregate_limit: aggregate,
        no_pan_rate: twenty,
        shares_threshold_with: shares,
        payer: PayerRule::SpecifiedPerson,
        base: TaxBase::WholeSum,
    };

    let r2025 = crate::regime::ACT_2025_START;
    vec![
        rule(
            Contractor,
            Act1961,
            "194C",
            C23_194C,
            FY23_START,
            Some(FY23_END),
            pct(1, 0),
            pct(2, 0),
            Some(rupees(30_000)),
            Some(rupees(100_000)),
            None,
        ),
        rule(
            Commission,
            Act1961,
            "194H",
            C23_194H,
            FY23_START,
            Some(FY23_END),
            pct(5, 0),
            pct(5, 0),
            None,
            Some(rupees(15_000)),
            None,
        ),
        rule(
            ProfessionalFees,
            Act1961,
            "194J(1)(a)",
            C23_194J,
            FY23_START,
            Some(FY23_END),
            pct(10, 0),
            pct(10, 0),
            None,
            Some(rupees(30_000)),
            None,
        ),
        rule(
            TechnicalFees,
            Act1961,
            "194J(1)(b)",
            C23_194J,
            FY23_START,
            Some(FY23_END),
            pct(2, 0),
            pct(2, 0),
            None,
            Some(rupees(30_000)),
            None,
        ),
        rule(
            DirectorRemuneration,
            Act1961,
            "194J(1)(ba)",
            C23_194J_BA,
            FY23_START,
            Some(FY23_END),
            pct(10, 0),
            pct(10, 0),
            None,
            None,
            None,
        ),
        rule(
            Perquisite,
            Act1961,
            "194R",
            C23_194R,
            FY23_START,
            Some(FY23_END),
            pct(10, 0),
            pct(10, 0),
            None,
            Some(rupees(20_000)),
            None,
        ),
        TdsRule {
            payer: PayerRule::AnyPerson {
                within_limit: WithinLimit::Aggregate(rupees(50_000)),
            },
            ..rule(
                VirtualDigitalAsset,
                Act1961,
                "194S",
                C23_194S,
                FY23_START,
                Some(FY23_END),
                pct(1, 0),
                pct(1, 0),
                None,
                Some(rupees(10_000)),
                None,
            )
        },
        TdsRule {
            payer: PayerRule::Buyer,
            base: TaxBase::ExcessOver(rupees(5_000_000)),
            no_pan_rate: pct(5, 0),
            ..rule(
                PurchaseOfGoods,
                Act1961,
                "194Q",
                C23_194Q,
                FY23_START,
                Some(FY23_END),
                pct(1, 1),
                pct(1, 1),
                None,
                None,
                None,
            )
        },
        TdsRule {
            payer: PayerRule::Interest(BankInterest {
                senior_limit: rupees(50_000),
                senior_section: S194A,
                other_limit: rupees(40_000),
                other_section: S194A,
            }),
            ..rule(
                Interest,
                Act1961,
                S194A,
                C23_194A,
                FY23_START,
                Some(FY23_END),
                pct(10, 0),
                pct(10, 0),
                None,
                Some(rupees(5_000)),
                None,
            )
        },
        rule(
            Contractor,
            Act1961,
            "194C",
            C194C,
            FY24_START,
            Some(LAST_1961),
            pct(1, 0),
            pct(2, 0),
            Some(rupees(30_000)),
            Some(rupees(100_000)),
            None,
        ),
        rule(
            Contractor,
            Act2025,
            "393(1) Sl. 6(i)",
            C393_6I,
            r2025,
            None,
            pct(1, 0),
            pct(2, 0),
            Some(rupees(30_000)),
            Some(rupees(100_000)),
            None,
        ),
        rule(
            Commission,
            Act1961,
            "194H",
            C194H_5,
            FY24_START,
            Some(date!(2024 - 09 - 30)),
            pct(5, 0),
            pct(5, 0),
            None,
            Some(rupees(15_000)),
            None,
        ),
        rule(
            Commission,
            Act1961,
            "194H",
            C194H_2_15,
            date!(2024 - 10 - 01),
            Some(date!(2025 - 03 - 31)),
            pct(2, 0),
            pct(2, 0),
            None,
            Some(rupees(15_000)),
            None,
        ),
        rule(
            Commission,
            Act1961,
            "194H",
            C194H_2_20,
            FY25_START,
            Some(LAST_1961),
            pct(2, 0),
            pct(2, 0),
            None,
            Some(rupees(20_000)),
            None,
        ),
        rule(
            Commission,
            Act2025,
            "393(1) Sl. 1(ii)",
            C393_1II,
            r2025,
            None,
            pct(2, 0),
            pct(2, 0),
            None,
            Some(rupees(20_000)),
            None,
        ),
        rule(
            ProfessionalFees,
            Act1961,
            "194J(1)(a)",
            C194J_30,
            FY24_START,
            Some(date!(2025 - 03 - 31)),
            pct(10, 0),
            pct(10, 0),
            None,
            Some(rupees(30_000)),
            None,
        ),
        rule(
            ProfessionalFees,
            Act1961,
            "194J(1)(a)",
            C194J_50,
            FY25_START,
            Some(LAST_1961),
            pct(10, 0),
            pct(10, 0),
            None,
            Some(rupees(50_000)),
            None,
        ),
        rule(
            ProfessionalFees,
            Act2025,
            "393(1) Sl. 6(iii)",
            C393_6III,
            r2025,
            None,
            pct(10, 0),
            pct(10, 0),
            None,
            Some(rupees(50_000)),
            Some(TechnicalFees),
        ),
        rule(
            TechnicalFees,
            Act1961,
            "194J(1)(b)",
            C194J_30,
            FY24_START,
            Some(date!(2025 - 03 - 31)),
            pct(2, 0),
            pct(2, 0),
            None,
            Some(rupees(30_000)),
            None,
        ),
        rule(
            TechnicalFees,
            Act1961,
            "194J(1)(b)",
            C194J_50,
            FY25_START,
            Some(LAST_1961),
            pct(2, 0),
            pct(2, 0),
            None,
            Some(rupees(50_000)),
            None,
        ),
        rule(
            TechnicalFees,
            Act2025,
            "393(1) Sl. 6(iii)",
            C393_6III,
            r2025,
            None,
            pct(2, 0),
            pct(2, 0),
            None,
            Some(rupees(50_000)),
            Some(ProfessionalFees),
        ),
        rule(
            DirectorRemuneration,
            Act1961,
            "194J(1)(ba)",
            C194J_BA,
            FY24_START,
            Some(LAST_1961),
            pct(10, 0),
            pct(10, 0),
            None,
            None,
            None,
        ),
        rule(
            DirectorRemuneration,
            Act2025,
            "393(1) Sl. 6(iii)(c)",
            C393_6III_C,
            r2025,
            None,
            pct(10, 0),
            pct(10, 0),
            None,
            None,
            None,
        ),
        rule(
            Perquisite,
            Act1961,
            "194R",
            C194R,
            FY24_START,
            Some(LAST_1961),
            pct(10, 0),
            pct(10, 0),
            None,
            Some(rupees(20_000)),
            None,
        ),
        rule(
            Perquisite,
            Act2025,
            "393(1) Sl. 8(iv)",
            C393_8IV,
            r2025,
            None,
            pct(10, 0),
            pct(10, 0),
            None,
            Some(rupees(20_000)),
            None,
        ),
        TdsRule {
            payer: PayerRule::AnyPerson {
                within_limit: WithinLimit::Aggregate(rupees(50_000)),
            },
            ..rule(
                VirtualDigitalAsset,
                Act1961,
                "194S",
                C194S,
                FY24_START,
                Some(LAST_1961),
                pct(1, 0),
                pct(1, 0),
                None,
                Some(rupees(10_000)),
                None,
            )
        },
        TdsRule {
            payer: PayerRule::AnyPerson {
                within_limit: WithinLimit::Unsettled(VDA_2025_WITHIN_LIMIT),
            },
            ..rule(
                VirtualDigitalAsset,
                Act2025,
                "393(1) Sl. 8(vi)",
                C393_8VI,
                r2025,
                None,
                pct(1, 0),
                pct(1, 0),
                None,
                Some(rupees(10_000)),
                None,
            )
        },
        TdsRule {
            payer: PayerRule::Buyer,
            base: TaxBase::ExcessOver(rupees(5_000_000)),
            no_pan_rate: pct(5, 0),
            ..rule(
                PurchaseOfGoods,
                Act1961,
                "194Q",
                C194Q,
                FY24_START,
                Some(LAST_1961),
                pct(1, 1),
                pct(1, 1),
                None,
                None,
                None,
            )
        },
        TdsRule {
            payer: PayerRule::Buyer,
            base: TaxBase::ExcessOver(rupees(5_000_000)),
            no_pan_rate: pct(5, 0),
            ..rule(
                PurchaseOfGoods,
                Act2025,
                "393(1) Sl. 8(ii)",
                C393_8II,
                r2025,
                None,
                pct(1, 1),
                pct(1, 1),
                None,
                None,
                None,
            )
        },
        TdsRule {
            payer: PayerRule::Interest(BankInterest {
                senior_limit: rupees(50_000),
                senior_section: S194A,
                other_limit: rupees(40_000),
                other_section: S194A,
            }),
            ..rule(
                Interest,
                Act1961,
                S194A,
                C194A_FY24,
                FY24_START,
                Some(date!(2025 - 03 - 31)),
                pct(10, 0),
                pct(10, 0),
                None,
                Some(rupees(5_000)),
                None,
            )
        },
        TdsRule {
            payer: PayerRule::Interest(BankInterest {
                senior_limit: rupees(100_000),
                senior_section: S194A,
                other_limit: rupees(50_000),
                other_section: S194A,
            }),
            ..rule(
                Interest,
                Act1961,
                S194A,
                C194A_FY25,
                FY25_START,
                Some(LAST_1961),
                pct(10, 0),
                pct(10, 0),
                None,
                Some(rupees(10_000)),
                None,
            )
        },
        TdsRule {
            payer: PayerRule::Interest(BankInterest {
                senior_limit: rupees(100_000),
                senior_section: S393_5II_SENIOR,
                other_limit: rupees(50_000),
                other_section: S393_5II_OTHER,
            }),
            ..rule(
                Interest,
                Act2025,
                S393_5III,
                C393_5III,
                r2025,
                Some(date!(2027 - 03 - 31)),
                pct(10, 0),
                pct(10, 0),
                None,
                Some(rupees(10_000)),
                None,
            )
        },
        // Rent in 2025-26 (round s111). Before it the limit was one for the year.
        rule(
            RentMachinery,
            Act1961,
            "194-I(a)",
            C194I_FY25,
            FY25_START,
            Some(LAST_1961),
            pct(2, 0),
            pct(2, 0),
            None,
            Some(rupees(50_000)),
            Some(RentLandBuilding),
        ),
        TdsRule {
            payer: PayerRule::AnyPerson {
                within_limit: WithinLimit::RefusedAbove(rupees(50_000), RENT_WITHIN_LIMIT_1961),
            },
            ..rule(
                RentLandBuilding,
                Act1961,
                "194-I(b)",
                C194I_FY25,
                FY25_START,
                Some(LAST_1961),
                pct(10, 0),
                pct(10, 0),
                None,
                Some(rupees(50_000)),
                Some(RentMachinery),
            )
        },
        rule(
            RentMachinery,
            Act2025,
            "393(1) Sl. 2(ii) D(a)",
            C393_2II,
            r2025,
            None,
            pct(2, 0),
            pct(2, 0),
            None,
            Some(rupees(50_000)),
            Some(RentLandBuilding),
        ),
        TdsRule {
            payer: PayerRule::AnyPerson {
                within_limit: WithinLimit::RefusedAbove(rupees(50_000), RENT_WITHIN_LIMIT),
            },
            ..rule(
                RentLandBuilding,
                Act2025,
                "393(1) Sl. 2(ii) D(b)",
                C393_2II,
                r2025,
                None,
                pct(10, 0),
                pct(10, 0),
                None,
                Some(rupees(50_000)),
                Some(RentMachinery),
            )
        },
    ]
}

/// The TDS rule version for `nature` on `date`.
pub fn tds_rule(nature: TdsNature, date: Date) -> Outcome<TdsRule> {
    regime_for(date).and_then(|_| {
        match tds_rules()
            .into_iter()
            .find(|r| r.nature == nature && r.applies_on(date))
        {
            Some(rule) => Outcome::Value(rule),
            None => Outcome::unsupported(
                format!("TDS on {} on {date}", nature.label()),
                if nature.limited_by_month() {
                    "Rent is worked from 1-4-2025. Before it section 194-I had a limit for the year, \
                     and its text of those years was not read; work an earlier deduction out by \
                     hand."
                } else {
                    "Ledgerly has no rule version for this nature on this date."
                },
            ),
        }
    })
}

const C206C_1: &str = "Income-tax Act 1961 s.206C(1) Table: (i) liquor 1%, (ii) tendu leaves \
     5%, (iii) timber or other forest produce under a forest lease and (iv) timber by other mode \
     2% (\"two and one-half\" until Act 7 of 2025 from 1-4-2025; \"or any other forest \
     produce\" inserted in (iii) from 1-4-2025), (vi) scrap 1%, (vii) coal, lignite or iron \
     ore 1%; s.206CC: without PAN the higher of twice the rate or 5%, not above 20% \
     (incometaxindia.gov.in/income-tax-act, read 2026-11-29).";
const C206C_1C: &str = "Income-tax Act 1961 s.206C(1C) Table: parking lot, toll plaza, mining \
     and quarrying 2% each; s.206CC: without PAN the higher of twice the rate or 5%, not above \
     20% (incometaxindia.gov.in/income-tax-act, read 2026-11-29).";
const C206C_1H: &str = "Income-tax Act 1961 s.206C(1H): a seller receiving consideration for \
     goods above Rs 50 lakh in the year collects at receipt 0.1 per cent of the consideration \
     exceeding Rs 50 lakh; first proviso, without PAN s.206CC(1)(ii) reads one per cent; second \
     proviso, not where the buyer has deducted TDS on the goods; third proviso (Act 7 of 2025), \
     not from 1-4-2025 (incometaxindia.gov.in/income-tax-act, read 2026-11-30).";
const C394: &str = "Income-tax Act 2025 s.394(1) Table as amended by the Finance Act 2026 \
     (Act No. 4 of 2026) w.e.f. 1-4-2026: Sl. 1 liquor, 2 tendu leaves, 3 timber or forest \
     produce, 4 scrap, 5 coal, lignite or iron ore, 9 parking lot, toll plaza, mine or quarry, \
     2% each; s.397(2)(b)(ii): without PAN the higher of twice the rate or 5%, not above 20% \
     (incometaxindia.gov.in/income-tax-act-2025, read 2026-11-29).";

/// Every TCS rule version Ledgerly has.
#[allow(clippy::too_many_lines, reason = "a table of rule versions")]
pub fn tcs_rules() -> Vec<TcsRule> {
    use Regime::{Act1961, Act2025};
    use TcsNature::{
        Liquor, Minerals, MiningQuarrying, OtherForestProduceLease, ParkingLot, SaleOfGoods, Scrap,
        TenduLeaves, TimberForestLease, TimberOther, TollPlaza,
    };
    let r2025 = crate::regime::ACT_2025_START;
    let rule = |nature, regime, section, citation, from, to, rate| TcsRule {
        nature,
        regime,
        section,
        citation,
        from,
        to,
        rate,
    };
    let till_fy25 = Some(date!(2025 - 03 - 31));
    let mut rules = vec![
        rule(
            Liquor,
            Act1961,
            "206C(1)(i)",
            C206C_1,
            FY24_START,
            Some(LAST_1961),
            pct(1, 0),
        ),
        rule(
            Liquor,
            Act2025,
            "394(1) Sl. 1",
            C394,
            r2025,
            None,
            pct(2, 0),
        ),
        rule(
            TenduLeaves,
            Act1961,
            "206C(1)(ii)",
            C206C_1,
            FY24_START,
            Some(LAST_1961),
            pct(5, 0),
        ),
        rule(
            TenduLeaves,
            Act2025,
            "394(1) Sl. 2",
            C394,
            r2025,
            None,
            pct(2, 0),
        ),
        rule(
            TimberForestLease,
            Act1961,
            "206C(1)(iii)",
            C206C_1,
            FY24_START,
            till_fy25,
            pct(25, 1),
        ),
        rule(
            TimberForestLease,
            Act1961,
            "206C(1)(iii)",
            C206C_1,
            FY25_START,
            Some(LAST_1961),
            pct(2, 0),
        ),
        rule(
            TimberForestLease,
            Act2025,
            "394(1) Sl. 3",
            C394,
            r2025,
            None,
            pct(2, 0),
        ),
        rule(
            TimberOther,
            Act1961,
            "206C(1)(iv)",
            C206C_1,
            FY24_START,
            till_fy25,
            pct(25, 1),
        ),
        rule(
            TimberOther,
            Act1961,
            "206C(1)(iv)",
            C206C_1,
            FY25_START,
            Some(LAST_1961),
            pct(2, 0),
        ),
        rule(
            TimberOther,
            Act2025,
            "394(1) Sl. 3",
            C394,
            r2025,
            None,
            pct(2, 0),
        ),
        rule(
            OtherForestProduceLease,
            Act1961,
            "206C(1)(iii)",
            C206C_1,
            FY25_START,
            Some(LAST_1961),
            pct(2, 0),
        ),
        rule(
            OtherForestProduceLease,
            Act2025,
            "394(1) Sl. 3",
            C394,
            r2025,
            None,
            pct(2, 0),
        ),
        rule(
            Scrap,
            Act1961,
            "206C(1)(vi)",
            C206C_1,
            FY24_START,
            Some(LAST_1961),
            pct(1, 0),
        ),
        rule(Scrap, Act2025, "394(1) Sl. 4", C394, r2025, None, pct(2, 0)),
        rule(
            Minerals,
            Act1961,
            "206C(1)(vii)",
            C206C_1,
            FY24_START,
            Some(LAST_1961),
            pct(1, 0),
        ),
        rule(
            Minerals,
            Act2025,
            "394(1) Sl. 5",
            C394,
            r2025,
            None,
            pct(2, 0),
        ),
        rule(
            ParkingLot,
            Act1961,
            "206C(1C)",
            C206C_1C,
            FY24_START,
            Some(LAST_1961),
            pct(2, 0),
        ),
        rule(
            ParkingLot,
            Act2025,
            "394(1) Sl. 9",
            C394,
            r2025,
            None,
            pct(2, 0),
        ),
        rule(
            TollPlaza,
            Act1961,
            "206C(1C)",
            C206C_1C,
            FY24_START,
            Some(LAST_1961),
            pct(2, 0),
        ),
        rule(
            TollPlaza,
            Act2025,
            "394(1) Sl. 9",
            C394,
            r2025,
            None,
            pct(2, 0),
        ),
        rule(
            MiningQuarrying,
            Act1961,
            "206C(1C)",
            C206C_1C,
            FY24_START,
            Some(LAST_1961),
            pct(2, 0),
        ),
        rule(
            MiningQuarrying,
            Act2025,
            "394(1) Sl. 9",
            C394,
            r2025,
            None,
            pct(2, 0),
        ),
        rule(
            SaleOfGoods,
            Act1961,
            "206C(1H)",
            C206C_1H,
            FY24_START,
            till_fy25,
            pct(1, 1),
        ),
        rule(
            OtherForestProduceLease,
            Act1961,
            "206C(1)(v)",
            C24_206C_1V,
            FY24_START,
            till_fy25,
            pct(25, 1),
        ),
    ];
    rules.extend(tcs_rules_2023_24());
    rules
}

// Financial year 2023-24 (round s61): s.206C as it stood in 2023.
const C23_206C_1: &str = "Income-tax Act 1961 s.206C(1) as in 2023 (wm.incometaxindia.gov.in/w/\
     section-206c-33, read 2026-12-08): (i) liquor 1%, (ii) tendu leaves 5%, (iii) timber under a \
     forest lease, (iv) timber by any other mode and (v) any other forest produce not being timber \
     or tendu leaves 2.5% each, (vi) scrap 1%, (vii) coal, lignite or iron ore 1%; s.206CC \
     (section-206cc-5): without PAN the higher of twice the rate or 5%, not above 20%.";
const C23_206C_1C: &str = "Income-tax Act 1961 s.206C(1C) as in 2023 (wm.incometaxindia.gov.in/w/\
     section-206c-33, read 2026-12-08): parking lot, toll plaza, mining and quarrying 2% each; \
     s.206CC (section-206cc-5): without PAN the higher of twice the rate or 5%, not above 20%.";
const C23_206C_1H: &str = "Income-tax Act 1961 s.206C(1H) as in 2023 (wm.incometaxindia.gov.in/w/\
     section-206c-33, read 2026-12-08): a seller receiving consideration for goods above Rs 50 \
     lakh in the year collects at receipt 0.1 per cent of the consideration exceeding Rs 50 lakh; \
     first proviso, without PAN or Aadhaar s.206CC(1)(ii) reads one per cent; second proviso, not \
     where the buyer has deducted TDS on the goods; s.206C(9) names only sub-sections (1) and \
     (1C).";
const C24_206C_1V: &str = "Income-tax Act 1961 s.206C(1) Table (v) as in 2024 \
     (wm.incometaxindia.gov.in/w/section-206c-34 and -35, the Finance Act 2024 and Finance (No. 2) \
     Act 2024 texts, read 2026-12-08): any other forest produce not being timber or tendu leaves \
     2.5% (omitted by Act 7 of 2025 from 1-4-2025, when (iii) took in other forest produce under a \
     forest lease); s.206CC: without PAN the higher of twice the rate or 5%, not above 20%.";

/// The TCS rule versions of financial year 2023-24, each citing the 2023 text and ending on
/// 31 March 2024.
fn tcs_rules_2023_24() -> Vec<TcsRule> {
    use TcsNature::{
        Liquor, Minerals, MiningQuarrying, OtherForestProduceLease, ParkingLot, SaleOfGoods, Scrap,
        TenduLeaves, TimberForestLease, TimberOther, TollPlaza,
    };
    let rule = |nature, section, citation, rate| TcsRule {
        nature,
        regime: Regime::Act1961,
        section,
        citation,
        from: FY23_START,
        to: Some(FY23_END),
        rate,
    };
    vec![
        rule(Liquor, "206C(1)(i)", C23_206C_1, pct(1, 0)),
        rule(TenduLeaves, "206C(1)(ii)", C23_206C_1, pct(5, 0)),
        rule(TimberForestLease, "206C(1)(iii)", C23_206C_1, pct(25, 1)),
        rule(TimberOther, "206C(1)(iv)", C23_206C_1, pct(25, 1)),
        rule(
            OtherForestProduceLease,
            "206C(1)(v)",
            C23_206C_1,
            pct(25, 1),
        ),
        rule(Scrap, "206C(1)(vi)", C23_206C_1, pct(1, 0)),
        rule(Minerals, "206C(1)(vii)", C23_206C_1, pct(1, 0)),
        rule(ParkingLot, "206C(1C)", C23_206C_1C, pct(2, 0)),
        rule(TollPlaza, "206C(1C)", C23_206C_1C, pct(2, 0)),
        rule(MiningQuarrying, "206C(1C)", C23_206C_1C, pct(2, 0)),
        rule(SaleOfGoods, "206C(1H)", C23_206C_1H, pct(1, 1)),
    ]
}

/// The TCS rule version for `nature` on `date`.
pub fn tcs_rule(nature: TcsNature, date: Date) -> Outcome<TcsRule> {
    regime_for(date).and_then(|_| {
        match tcs_rules()
            .into_iter()
            .find(|r| r.nature == nature && r.applies_on(date))
        {
            Some(rule) => Outcome::Value(rule),
            None => Outcome::unsupported(
                format!("TCS on {} on {date}", nature.label()),
                "Ledgerly has no rule version for this nature on this date.",
            ),
        }
    })
}
