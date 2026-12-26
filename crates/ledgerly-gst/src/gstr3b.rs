//! GSTR-3B working (books vs portal). **Card G10** implements this module.
//!
//! Frozen interface (plan card G10):
//!
//! ```text
//! pub struct Gstr3bWorking { .. }   // defined by G10
//! pub fn build_gstr3b(books: &Books, gstin: &Gstin, period: Period, pack: &RulePack, portal: Option<&Gstr3bPortalValues>) -> Result<Outcome<Gstr3bWorking>, GstError>;
//! ```
//!
//! # What is worked out
//!
//! Tables 3.1 and 3.2 are locked on the portal (spec 6.3), so Ledgerly does not file 3B. It works
//! out two tables from the books and lists where they differ from what the user reads off the
//! portal:
//!
//! * **3.1(a)**, outward taxable supplies (other than zero rated, nil rated and exempted): the sum
//!   of the taxable value of every line that G6 classifies as `Taxable` or `DeemedExport`, and the
//!   tax on it from G4. Deemed exports are here because the GST portal's GSTR-3B help fills
//!   3.1(a) from GSTR-1 tables 4A and 6C (tutorial.gst.gov.in/userguide/returns/GSTR3B.htm, read
//!   2026-11-28).
//! * **3.1(b)**, outward taxable supplies (zero rated): the taxable value of every line that G6
//!   classifies as an export of goods or a supply to an SEZ, with or without payment of IGST,
//!   and the IGST that G4 charges on those with payment (none under bond or LUT, IGST Act
//!   s.16(3)). The same help page fills 3.1(b) from GSTR-1 tables 6A and 6B.
//! * **3.1(c)**, nil rated and exempted outward supplies, and **3.1(e)**, non-GST outward
//!   supplies: the value of the lines G6 classifies `NilRated` or `Exempt`, and `NonGst` (the same
//!   help page: GSTR-1 table 8 columns 2 and 3, and column 4).
//! * **3.2**, inter-State supplies to unregistered persons, composition taxable persons and UIN
//!   holders: the 3.1(a) value and IGST of every sale charged IGST whose party is unregistered
//!   (or a consumer, or no party at all), composition or a UIN holder, by place of supply. They
//!   stay in 3.1(a) too: CBIC Circular 170/02/2022-GST para 3.2 says the table is furnished
//!   "place of supply-wise, even though the details of said supplies are already part of" Table
//!   3.1 (read 2026-11-28, gstcouncil.gov.in copy).
//! * **5**, exempt, nil rated and non-GST inward supplies: the value of the forward-charge
//!   purchase lines that are `Exempt` or `NilRated` (row (a)) and `NonGst` (row (b)), in the
//!   inter-State column when the purchase is charged IGST heads and the intra-State column
//!   otherwise (GSTN manual "Create and Submit GSTR-3B", read 2026-11-28). Row (a)'s heading names
//!   "suppliers under composition scheme" (tutorial.gst.gov.in, read 2026-12-20), so every line of
//!   a purchase from a composition supplier that is not under reverse charge is in row (a), a
//!   non-GST line apart (row (b)); an inter-State one makes the working `Unsupported`, naming it,
//!   as the product has it corrected first (round s75; CGST Act s.10(4): such a supplier
//!   collects no tax, so there is no credit either). A *taxable* line from an unregistered
//!   supplier is not in table 5: its heading names neither it nor a composition supplier, and no
//!   source read says otherwise; its exempt, nil rated and non-GST lines are in rows (a) and (b)
//!   like any supplier's, which needs the supplier's State (else the working is `Unsupported`,
//!   naming the voucher). A voucher that posts tax from such a supplier makes the whole working
//!   `Unsupported`, naming it: its credit and its table 5 position cannot both be known, and a
//!   total that left it out would be a wrong number. Lines of a purchase routed to reverse charge
//!   are not counted here.
//! * **Claimable credit of 4(A)(5)** ([`Gstr3bWorking::itc_all_other`]): the tax on every
//!   purchase line that G7 finds `Eligible`; the payment of tax uses it. Tax on `Blocked` and
//!   `Ineligible` lines is never added; it is shown separately in
//!   [`Gstr3bWorking::itc_not_claimable`]. 4(A)(5) as the form has it, ineligible credit
//!   included, is [`Gstr3bWorking::itc_available_all_other`] (next bullet).
//! * **4(A)(3), 4(A)(5), 4(B)(1) and 4(C)** as the form is filled since CBIC Circular
//!   170/02/2022-GST (6 July 2022; read 2026-11-28 at gstcouncil.gov.in) para 4.3, in
//!   [`Gstr3bWorking::itc_table_4`]: 4(A) holds all credit, eligible and ineligible (para 4.3 A);
//!   credit ineligible under s.17(5), and the Rules 38, 42 and 43 reversals, go in 4(B)(1) (para
//!   4.3 B); 4(C) = 4(A) - 4(B) (para 4.3 D). A line the user marked ineligible for input credit
//!   is taken as s.17(5) credit and goes in 4(B)(1): the help page "GSTR-3B report"
//!   (help.tallysolutions.com/gstr-3b-report/, read 2026-11-28) lists purchases with "Is
//!   ineligible for input credit?" enabled under 4(D)(1) "As per section 17(5)" of its report,
//!   and says those details "will be reported in section 4B.1 (ITC Reversed) instead of section
//!   4D.1". A line
//!   with no input tax (exempt, or a supplier who cannot charge tax) is in no row: a taxed one
//!   makes table 4 `Unsupported`. 4(B)(2) is the Rule 37(1) reversal (the 180-day rule) of the
//!   period, worked out by [`crate::rule37_period`] when [`build_gstr3b_with_cycle`] is given the filing frequency: para
//!   4.3 C puts "rule 37 of CGST Rules (non-payment of consideration to supplier within 180
//!   days)" in 4(B)(2) and lets the credit "be reclaimed in Table 4(A)(5)" and shown in 4(D)(1)
//!   (read 2026-12-20, gstcouncil.gov.in). When the Rule 37 part of 4(B)(2) cannot be worked
//!   out, 4(C) stays before it ([`ItcTable4::net_before_4b2`]); the credit that Rule 37(2) lets the
//!   user reclaim is shown apart ([`ItcTable4::reclaimable`]) because that rule names no return.
//!   **Journal reversals and reclaims** (round s93, [`crate::itc_adjustment`]): a journal marked as
//!   an input credit adjustment puts its amount in 4(B)(2) ([`ItcTable4::reversed_other`], a
//!   reversal under s.16(2)(b), s.16(2)(c) or another reason dated in the period) or in 4(A)(5)
//!   and 4(D)(1) ([`ItcTable4::reclaimed`], a reclaim dated in the period); 4(C) follows from the
//!   rows. A reclaim above what was reversed and not yet reclaimed makes table 4 `Unsupported`,
//!   naming the voucher. Interest under s.50 is not worked out. **4(D)(2)** (round s91, [`ItcTable4::ineligible_other`]) holds
//!   credit not available under s.16(4) or because an intra-State supply was received in another
//!   State; para 4.3 A leaves it out of 4(A) and para 4.3 F says it "may be reported" in 4(D)(2)
//!   (read 2026-12-20). A line the user marked with the reason time limit or place of supply
//!   (`LineRareFields::ineligible_reason`) goes there and in neither 4(A) nor 4(B)(1); so does
//!   every line of a purchase that is charged CGST and SGST (or UTGST) while its place of supply
//!   is not the State of the company's registration (the supplier's State is the place of supply
//!   under those heads), and so does every line of a purchase whose supplier's invoice is past the
//!   s.16(4) limit (round s110; *Time limit of the credit* below). A mark without a reason, and a mark from a master or the company, stay
//!   s.17(5): 4(A) and 4(B)(1), as before. A debit note or a reverse-charge purchase touching
//!   4(D)(2) credit makes the working `Unsupported`, naming the voucher. An invoice
//!   whose tax rounds differently as one figure than as its eligible and marked parts makes table
//!   4 `Unsupported`, as no rule says how the rounded tax is split.
//!
//! The figures are computed from the invoice vouchers by the engine, never from ledger balances,
//! so a journal posted straight to a tax ledger is not seen.
//!
//! # Which vouchers belong to the period
//!
//! * Outward (sales) vouchers: those whose time of supply falls in the period. The time of supply
//!   is the supply date when set, otherwise the voucher date, as in G4 (the full time-of-supply
//!   rules, card G12, are not applied; a payment dated before the invoice without a supply date is
//!   `Unsupported`).
//! * Purchase vouchers: those whose voucher date falls in the period. ITC is shown in the period
//!   in which the purchase is recorded. The conditions of CGST Act s.16(2) (2B match,
//!   receipt of goods, payment to the supplier) are **not** checked, so 4(A)(5) is the
//!   credit the books could claim, not what 2B allows. The rule set for a purchase is selected by
//!   its time of supply as for sales.
//! * Optional and cancelled vouchers are not in the books and are left out. Regular and post-dated
//!   vouchers dated in the period are included.
//!
//! # Time limit of the credit (round s110)
//!
//! A purchase with a supplier's invoice date (`Voucher::reference_date`) is checked against
//! s.16(4) by [`crate::return_facts::credit_timing`], which needs no mark on the voucher. Too
//! late: its tax is in 4(D)(2) only, whatever its lines are marked. Not settled by the dates
//! recorded: the working is `Unsupported`, naming the purchase and what to record. A purchase
//! with **no** invoice date is counted as before, as in time: the books hold no date to compare.
//! A reverse-charge purchase from a registered supplier that is too late makes 4(A)(3)
//! `Unsupported`, as how that credit is reported is not worked out; from an unregistered supplier
//! the document is the company's own invoice (s.31(3)(f)), whose date is not compared. A debit
//! note on a purchase whose credit was too late is refused like one on a marked purchase.
//!
//! # Rounding
//!
//! Each tax head is rounded once per voucher, half away from zero, to the paisa (G4's policy), and
//! the voucher totals are added. For a purchase, only the eligible lines are summed before the
//! rounding, so a voucher with some blocked lines can differ by a paisa from the supplier's
//! invoice total. This is a product policy, not a rule of the Act.
//!
//! # Reverse charge purchases (tables 3.1(d) and 4(A)(3))
//!
//! Purchases under reverse charge belong to tables 3.1(d) and 4(A)(3), not to 3.1(a) or 4(A)(5)
//! (CGST Act s.9(3); "output tax" of s.2(82) excludes tax payable on reverse charge). A purchase
//! goes to these tables when it is marked reverse charge, when its supplier is unregistered, or
//! when it is not marked, posts no GST and a line matches a notified class of the pack (see
//! [`crate::rcm`]); a supplier's invoice that charges GST stays a forward-charge purchase.
//!
//! * **3.1(d)**, inward supplies liable to reverse charge: the taxable value and tax of every
//!   purchase that [`crate::rcm::reverse_charge_for_company`] finds `Payable`, in the period of
//!   its time of supply (`Voucher::supply_date`, which under reverse charge follows CGST Act
//!   s.12(3) and s.13(3) and is entered by the user). Tax is rounded once per head per voucher.
//! * **4(A)(3)**, ITC on inward supplies liable to reverse charge: the tax on the lines of those
//!   purchases that card G7 finds claimable. Rule 36(1)(b) of the CGST Rules allows the credit on
//!   the recipient's invoice "subject to the payment of tax", and s.49(4) lets the credit ledger
//!   pay only output tax, so the tax of 3.1(d) is paid in cash with the same return; the working
//!   shows the credit in the same period on that footing.
//!
//! The two tables are separate `Outcome`s ([`Gstr3bWorking::inward_reverse_charge`] and
//! [`Gstr3bWorking::itc_reverse_charge`]): a reverse-charge purchase that cannot be decided makes
//! them `Unsupported`, never the forward-charge tables, because its tax is in neither 3.1(a) nor
//! 4(A)(5). A credit that cannot be decided (for example a hired vehicle, whose s.17(5)(b)
//! exceptions depend on use) makes only 4(A)(3) `Unsupported`. A purchase that is not under reverse
//! charge and is from an unregistered supplier carries no tax and is in no table but table 5. It is
//! "not under reverse charge" only when it is entered as an invoice, posts no tax and no notified
//! class reaches its lines (`crate::rcm::untaxed_purchase_class`); where that cannot be told it
//! stays on the reverse-charge path as before.
//!
//! A reverse-charge purchase without a supply date is `Unsupported` when its voucher date is in
//! the period or up to 61 days before it (the 61st day after the invoice is the latest time of
//! supply under s.13(3)(b)), or when its payment date is in the period. Every reverse-charge
//! purchase of the period, decided or not, is listed in [`Gstr3bWorking::reverse_charge_purchases`].
//!
//! When the pack has no `rcm.classes` entry on a purchase's date (the bundled list starts on
//! 1 October 2019), an unmarked purchase that posts no GST on a taxable line is `Unsupported` (round s44).
//!
//! # Sales through an e-commerce operator (round s99)
//!
//! A sale marked section 52 (the operator collects tax at source) stays in 3.1(a) and 3.2 like
//! any other sale: GSTR-1 reports it in its own table and adds it to Table 14(a), which does not
//! fill GSTR-3B (GSTN advisory on Tables 14 and 15, read 2026-12-20,
//! <https://tutorial.gst.gov.in/downloads/news/updated_advisory_new_table1415_cr23892_sj_10.01.2024.pdf>).
//! A sale marked section 9(5) (the operator pays the tax) goes to 3.1.1(ii) only, net of the credit
//! notes on it, and is not in 3.1(a) or 3.2: the supplier "shall not include such supplies in
//! Table 3.1(a)" (GSTR-3B advisory on s.9(5), read 2026-12-20,
//! <https://tutorial.gst.gov.in/downloads/news/gstr_3b_sec_9_5_advisory_19_07_22.pdf>). Each such
//! sale and note must also be placed by GSTR-1 in Table 14(b), else the working is `Unsupported`
//! naming it, so 3.1.1(ii) is Table 14(b). A line that is not taxable, or a credit note whose
//! invoice cannot be found while the books hold sales through an operator, is `Unsupported`; a net
//! below zero is given from September 2024 and before makes only
//! [`Gstr3bWorking::ecommerce_pays`] `Unsupported` ([`NEGATIVE_3_1_FROM`]). The operator's own side
//! (3.1.1(i), Table 15) is not worked out.
//!
//! # Not decided (the result is `Unsupported`)
//!
//! * GST not enabled for the company, a company with several registrations (vouchers are not tied
//!   to one GSTIN), a composition registration (composition dealers do not file GSTR-3B), or a
//!   registration that starts after the period.
//! * A **debit note to a supplier** (a purchase return or price cut; round s84) reduces 4(A)(5)
//!   of the month it is dated in. The portal's help fills 4A(5) "on net basis" from GSTR-2B, so
//!   the supplier's credit notes come off ("Above sections covers Invoices, Debit notes and
//!   Credit notes on net basis"; tutorial.gst.gov.in/userguide/returns/GSTR3B.htm, read
//!   2026-12-20). Table 4(B)(2) is not used: Circular 170/02/2022-GST para 4.3 C gives it for
//!   Rule 37, s.16(2)(b) and (c) and mistakes, none of which a return of goods is. The tax is the
//!   note's, rounded once per head per note; whether it was eligible, blocked or marked comes from
//!   the purchase the note corrects, found through the note's reference (the supplier's invoice
//!   number, with the reference date when given), line by line through the purchase's lines on
//!   the same ledger. Eligible credit leaves 4(A)(5) and the claimable credit; blocked or marked
//!   credit leaves 4(A)(5), 4(B)(1) and the not-claimable figures, so 4(B)(1) does not reverse
//!   credit that was returned. A head that the notes take below zero (a return in a later month
//!   than the credit) is `Unsupported`: the help lets 4A(5) be negative but how 4(C) and the
//!   set-off carry it was not read. `Unsupported`, naming the note: a reverse-charge note or
//!   purchase, a composition or unregistered supplier, an exempt, nil-rated or non-GST line
//!   (table 5), a purchase not found or dated after the note, lines of a purchase on one ledger
//!   that differ in eligibility, and a note on a ledger the purchase has no line on. The timing
//!   of the supplier's own reporting (GSTR-2B shows the note in the month the supplier files it)
//!   is not known; the note's date is used.
//! * An **ordinary credit note** (round s83) reduces 3.1(a): the portal's help fills 3.1(a) from
//!   GSTR-1 tables 4A to 11 and the notes of table 9 ("9A to 9C"), and table 3.2 from 5A, `7B_1` and
//!   the same notes (GSTR-3B help FAQ 6, tutorial.gst.gov.in/userguide/returns/GSTR3B.htm, read
//!   2026-12-20). The note's taxable value and its tax in each head are taken off 3.1(a), and
//!   its value and IGST off the table 3.2 row of its recipient kind and place of supply when it
//!   is inter-State to an unregistered, composition or UIN recipient. A note counts only when
//!   GSTR-1 places it (the same builder, so the two returns agree: a note it leaves out, a Table 7
//!   row the notes take below zero, a duplicate number), else the working is `Unsupported`, naming
//!   the note and the reason. The note's period is that of its time of supply (its supply date,
//!   else its date). The exempt, nil-rated and non-GST lines of a note come
//!   off 3.1(c) and 3.1(e) (round s111): the same FAQ 6 has "Negative values may arise in these
//!   tables due to credit notes" beside 3.1(a), 3.1(b), 3.1(c), 3.1(e) and 3.2 (read 2026-12-25).
//!   Their table in GSTR-1 is not settled, which changes nothing here (module `gstr1::nil_notes`).
//!   A figure of 3.1(a), 3.1(c) or 3.1(e) below zero is given as it is
//!   from September 2024 ([`NEGATIVE_3_1_FROM`]); before, and in table 3.2, it is `Unsupported`:
//!   the help says the "system will provide the value as zero", and no source read says how the
//!   rest of a table 3.2 row is carried. CGST Act s.34(2) limits when a note may
//!   reduce tax (round s84, text read 2026-12-20, see [`crate::itc_conditions`]): a note on an
//!   invoice of an earlier financial year reduces tax when the return that declares it is
//!   furnished on or before the thirtieth day of November following that year
//!   ([`crate::return_facts::credit_note_timing`], round s110: a note of November is declared in
//!   December, too late), and is `Unsupported` after it. The invoice is found
//!   through the note's reference, else its reference date; a note with neither is
//!   `Unsupported`, saying to enter them. No limit applies inside a financial year. The day the
//!   annual return was furnished, when recorded, is the limit if it is earlier
//!   ([`ReturnFacts::annual_returns`], round s110). The Finance Act 2025 proviso
//!   (the supplier's reduction needs the recipient's reversal) is a fact of the recipient's books
//!   and is not checked.
//! * A **credit note on a supply to an SEZ or an export** (round s82) reduces 3.1(b): the portal's
//!   help fills 3.1(b) from GSTR-1 tables 6A and 6B and from the notes of table 9B "pertaining to
//!   invoices declared in Table-6A,6B" (tutorial.gst.gov.in/userguide/returns/GSTR3B.htm, FAQ 6,
//!   read 2026-12-20). The note's taxable value and IGST are taken off the figure, but only when
//!   GSTR-1 places the note too (its invoice found through its reference, with the same nature),
//!   so the two returns agree. A 3.1(b) figure that the notes take below zero is given
//!   as it is from September 2024 and is `Unsupported` before ([`NEGATIVE_3_1_FROM`]).
//! * Outward supplies under reverse charge, receipt vouchers that carry an advance (tax on
//!   advances needs the time-of-supply rules of card G12), outward lines that G6 classifies as
//!   advances, and zero-rated supplies G4 cannot price (no payment or LUT choice, an exported
//!   service).
//! * Anything G4, G6 or G7 returns `Unsupported` for, including a purchase whose "ineligible for
//!   input credit" settings conflict (see [`crate::itc`]). The reason names the voucher.
//!
//! # Errors
//!
//! [`GstError::NotFound`] when `gstin` is not a registration of the company or a voucher refers to
//! a missing master, [`GstError::Invalid`] when the G4/G6 results do not line up, and
//! [`GstError::Money`] on overflow.

use std::collections::BTreeMap;

use ledgerly_core::{
    Date, Decimal, Gstin, LedgerId, MoneyError, Outcome, Paise, Period, RoundingRule, StateCode,
    Unsupported, VoucherId, round_rupees_to_paise,
};
use ledgerly_model::cash_buyer::registered_buyer_note;
use ledgerly_model::{
    BaseVoucherKind, Books, EcommerceSection, Masters, RegistrationType, Taxability, Voucher,
    VoucherMode, VoucherStatus,
};

pub use ledgerly_gst_formats::gstr3b::{Gstr3bPortalValues, Gstr3bTaxAmounts};

use crate::GstError;
use crate::advance_book::{AdvanceRow, advance_tables};
use crate::classify::{SupplyKind, classify_line};
use crate::compute::{
    GstBreakup, LineSource, LineTax, NoTaxSupplier, TaxHeads, compute_voucher_tax, no_tax_supplier,
    purchase_heads,
};
use crate::gstr1::{ZeroRatedNote, first_unplaced_note, supply_of, zero_rated_note_gap};
use crate::itc::{IneligibleCause, ItcEligibility, itc_eligibility, purchase_line_of};
use crate::itc_adjustment::{AdjustmentsInPeriod, adjustments_in_period};
use crate::itc_conditions::{ReturnCycle, credit_note_time_limit};
use crate::own_transfers::books_for_return;
use crate::pack::{RulePack, RuleSet};
use crate::rcm::{
    RcmLiability, RcmPayable, reverse_charge, reverse_charge_for_company, unmarked_class_match,
};
use crate::registration::registration_books;
use crate::return_facts::{CreditTiming, ReturnFacts, credit_note_timing, credit_timing};
use crate::rule37_period::rule37_in_period_with_facts;
use crate::stray_outward::{is_money_ledger, stray_outward};
use crate::voucher_label::voucher_label as label;

/// One figure of the working that is compared with the portal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Gstr3bField {
    /// 3.1(a) total taxable value.
    OutwardTaxableValue,
    /// 3.1(a) integrated tax.
    OutwardIntegrated,
    /// 3.1(a) central tax.
    OutwardCentral,
    /// 3.1(a) state/UT tax.
    OutwardStateUt,
    /// 3.1(a) cess.
    OutwardCess,
    /// 4(A)(5) integrated tax.
    ItcIntegrated,
    /// 4(A)(5) central tax.
    ItcCentral,
    /// 4(A)(5) state/UT tax.
    ItcStateUt,
    /// 4(A)(5) cess.
    ItcCess,
}

/// One row of the books-vs-portal comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComparisonRow {
    /// Which figure.
    pub field: Gstr3bField,
    /// The figure worked out from the books.
    pub books: Paise,
    /// The figure the user read off the portal.
    pub portal: Paise,
    /// `books - portal`: positive when the books show more than the portal.
    pub difference: Paise,
}

/// The GSTR-3B working for one period of one registration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gstr3bWorking {
    /// The registration the working is for.
    pub gstin: Gstin,
    /// The return period.
    pub period: Period,
    /// Version of the rule pack the rates and blocked categories came from.
    pub pack_version: String,
    /// Table 3.1(a): total taxable value.
    pub outward_taxable_value: Paise,
    /// Table 3.1(a): tax.
    pub outward_tax: Gstr3bTaxAmounts,
    /// The vouchers that contribute to 3.1(a), in voucher id order.
    pub outward_vouchers: Vec<VoucherId>,
    /// The claimable part of table 4(A)(5), all other ITC: eligible lines only. 4(A)(5) itself
    /// is [`Gstr3bWorking::itc_available_all_other`].
    pub itc_all_other: Gstr3bTaxAmounts,
    /// The vouchers that contribute to 4(A)(5), in voucher id order.
    pub itc_vouchers: Vec<VoucherId>,
    /// Tax on purchase lines that is blocked (s.17(5)) or otherwise ineligible. Not in 4(A)(5).
    pub itc_not_claimable: Gstr3bTaxAmounts,
    /// The part of [`Gstr3bWorking::itc_not_claimable`] on lines marked ineligible (or blocked
    /// under s.17(5)): reported in table 4(A)(5) and reversed in 4(B)(1).
    pub itc_permanent_reversal: Gstr3bTaxAmounts,
    /// Table 4(A)(5) as the portal holds it: each purchase invoice's input tax on its eligible
    /// and ineligible lines together, rounded once per invoice (Circular 170/02/2022-GST para
    /// 4.3 A). Worked out even when [`Gstr3bWorking::itc_table_4`] is `Unsupported`, and the
    /// figure compared with the portal's 4(A)(5).
    pub itc_available_all_other: Gstr3bTaxAmounts,
    /// Tables 4(A)(3), 4(A)(5), 4(B)(1) and 4(C) as Circular 170/02/2022-GST para 4.3 asks (see
    /// the module docs). `Unsupported` when 4(A)(3) is, or a line cannot be placed in a row.
    pub itc_table_4: Outcome<ItcTable4>,
    /// Table 3.1(c): value of nil-rated and exempted outward supplies.
    pub outward_nil_exempt_value: Paise,
    /// Table 3.1(e): value of non-GST outward supplies.
    pub outward_non_gst_value: Paise,
    /// The vouchers that contribute to 3.1(c) or 3.1(e), in voucher id order.
    pub other_outward_vouchers: Vec<VoucherId>,
    /// Table 3.1(b): taxable value of zero-rated outward supplies (exports of goods, and
    /// supplies to SEZ developers and units), with and without payment of IGST, net of the
    /// credit notes on them.
    pub zero_rated_value: Paise,
    /// Table 3.1(b): tax. Only IGST and cess: a zero-rated supply is inter-State (IGST Act
    /// s.7(5)), and under bond or LUT it bears none.
    pub zero_rated_tax: Gstr3bTaxAmounts,
    /// The vouchers that contribute to 3.1(b), in voucher id order.
    pub zero_rated_vouchers: Vec<VoucherId>,
    /// Table 3.2: the inter-State supplies of 3.1(a) made to unregistered persons, composition
    /// taxable persons and UIN holders, one row per recipient kind and place of supply, in that
    /// order. `Unsupported` when a sale's recipient kind or place could not be read.
    pub inter_state_supplies: Outcome<Vec<InterStateSupply>>,
    /// Table 5: exempt, nil rated and non-GST inward supplies.
    pub inward_exempt: InwardExemptSupplies,
    /// Purchases under reverse charge in the period (by time of supply), and those whose
    /// reverse-charge position could not be decided: in neither 3.1(a) nor 4(A)(5).
    pub reverse_charge_purchases: Vec<VoucherId>,
    /// Table 3.1(d): inward supplies liable to reverse charge.
    pub inward_reverse_charge: Outcome<InwardReverseCharge>,
    /// Table 4(A)(3): input tax credit on inward supplies liable to reverse charge.
    pub itc_reverse_charge: Outcome<ItcReverseCharge>,
    /// Table 3.1.1(ii): services sold through an e-commerce operator that pays the tax under
    /// CGST Act s.9(5), net of the credit notes on them. These sales are not in 3.1(a) or 3.2.
    /// Before September 2024, `Unsupported` when the credit notes take a figure below zero.
    pub ecommerce_pays: Outcome<EcommercePays>,
    /// Books against portal, one row per figure; `None` when no portal values were given.
    pub comparison: Option<Vec<ComparisonRow>>,
}

/// Table 3.1.1(ii) of the GSTR-3B working: supplies on which the e-commerce operator pays the tax
/// under CGST Act s.9(5).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EcommercePays {
    /// Taxable value, net of credit notes.
    pub taxable_value: Paise,
    /// Tax, net of credit notes.
    pub tax: Gstr3bTaxAmounts,
    /// The sales and credit notes that make it up, in voucher id order.
    pub vouchers: Vec<VoucherId>,
}

/// Who a table 3.2 supply was made to (CBIC Circular 170/02/2022-GST para 3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InterStateRecipient {
    /// An unregistered person (a consumer, or a sale with no party).
    Unregistered,
    /// A registered person paying tax under CGST Act s.10 (composition).
    Composition,
    /// A UIN holder.
    Uin,
}

/// One row of table 3.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InterStateSupply {
    /// Who the supplies were made to.
    pub recipient: InterStateRecipient,
    /// Their place of supply.
    pub place_of_supply: StateCode,
    /// Total taxable value.
    pub taxable_value: Paise,
    /// Integrated tax.
    pub igst: Paise,
}

/// A value split by the inter-State and intra-State columns of table 5.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct InterIntra {
    /// Inter-State supplies.
    pub inter_state: Paise,
    /// Intra-State supplies.
    pub intra_state: Paise,
}

/// Table 5 of the working: the value of inward supplies that bear no tax.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct InwardExemptSupplies {
    /// Row (a): from composition suppliers, exempt and nil rated supplies.
    pub exempt_nil_composition: InterIntra,
    /// Row (b): supplies not covered by GST (non-GST).
    pub non_gst: InterIntra,
}

/// Table 3.1(d) of the working.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InwardReverseCharge {
    /// Total taxable value.
    pub taxable_value: Paise,
    /// Tax the recipient owes, paid in cash (CGST Act s.49(4) with s.2(82)).
    pub tax: Gstr3bTaxAmounts,
    /// The vouchers that contribute, in voucher id order.
    pub vouchers: Vec<VoucherId>,
    /// Of those, the vouchers not marked reverse charge: the liability is the law's, not the
    /// mark's, and the voucher should be marked.
    pub unmarked: Vec<VoucherId>,
}

/// Table 4(A)(3) of the working.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItcReverseCharge {
    /// Credit on the claimable lines.
    pub itc: Gstr3bTaxAmounts,
    /// Tax on reverse-charge lines that is blocked or otherwise ineligible: in 3.1(d), not here.
    pub not_claimable: Gstr3bTaxAmounts,
    /// The part of `not_claimable` on lines marked ineligible (or blocked under s.17(5)):
    /// reported in table 4(A)(3) and reversed in 4(B)(1).
    pub permanent_reversal: Gstr3bTaxAmounts,
    /// The vouchers with claimable credit, in voucher id order.
    pub vouchers: Vec<VoucherId>,
}

/// GSTR-3B table 4 as CBIC Circular 170/02/2022-GST para 4.3 asks it to be filled (see the
/// module docs). 4(B)(2) is the Rule 37(1) reversal of the return when it can be worked out, and
/// the journal reversals of [`ItcTable4::reversed_other`]; 4(D)(1) is [`ItcTable4::reclaimed`]. 4(C) is [`ItcTable4::net`] when 4(B)(2) is, else
/// [`ItcTable4::net_before_4b2`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItcTable4 {
    /// 4(A)(3): credit on inward supplies liable to reverse charge, ineligible credit included.
    pub reverse_charge: Gstr3bTaxAmounts,
    /// 4(A)(5): all other credit, ineligible credit included.
    pub all_other: Gstr3bTaxAmounts,
    /// 4(B)(1): credit reversed for good, here the s.17(5) credit of 4(A).
    pub reversed_permanently: Gstr3bTaxAmounts,
    /// 4(A) - 4(B)(1), before the 4(B)(2) Rule 37 reversal, with the journal adjustments of the
    /// return in it (the reclaim added, the journal reversal taken off: round s93). It is 4(C)
    /// only when the Rule 37 reversal is nil; see [`ItcTable4::net`].
    pub net_before_4b2: Gstr3bTaxAmounts,
    /// 4(B)(2) from journals: the input credit reversed under s.16(2)(b), s.16(2)(c) or another
    /// reason, dated in the period (round s93, [`crate::itc_adjustment`]). Nil when there is none.
    pub reversed_other: Gstr3bTaxAmounts,
    /// The input credit reclaimed by journals dated in the period: it is added to 4(A)(5) and
    /// shown again in 4(D)(1) (round s93). Nil when there is none. It is in
    /// [`ItcTable4::net_before_4b2`] but not in [`ItcTable4::all_other`].
    pub reclaimed: Gstr3bTaxAmounts,
    /// 4(D)(2): credit not available because of the s.16(4) time limit or the place of supply
    /// (rounds s91 and s110, Circular 170/02/2022-GST para 4.3 F). It is in no row of 4(A), 4(B) or 4(C).
    pub ineligible_other: Gstr3bTaxAmounts,
    /// 4(B)(2): the credit reversed in this return under Rule 37(1) (the 180-day rule), per tax
    /// head (round s73, [`crate::rule37_period`]). `Unsupported` when no filing frequency is
    /// recorded or a bill that could fall in the period cannot be worked out; then 4(C) is
    /// `net_before_4b2` and says so.
    pub reversed_rule_37: Outcome<Gstr3bTaxAmounts>,
    /// The credit Rule 37(2) lets the user reclaim in this return or after it: information beside
    /// the table. It is not in 4(A)(5) or 4(D)(1): Rule 37(2) and the circular name no return.
    pub reclaimable: Outcome<Gstr3bTaxAmounts>,
}

impl ItcTable4 {
    /// 4(C), net credit available: 4(A) - 4(B)(1) - 4(B)(2) (Circular 170/02/2022-GST para
    /// 4.3 D). `Unsupported` when 4(B)(2) is, or when the reversal is more than the credit in a
    /// head (the portal's treatment of a negative net credit was not read).
    ///
    /// # Errors
    /// [`GstError::Money`] on overflow.
    pub fn net(&self) -> Result<Outcome<Gstr3bTaxAmounts>, GstError> {
        let reversed = match &self.reversed_rule_37 {
            Outcome::Value(r) => *r,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u.clone())),
        };
        let net = sub_amounts(self.net_before_4b2, reversed)?;
        if [net.integrated, net.central, net.state_ut, net.cess]
            .iter()
            .any(|p| p.is_negative())
        {
            return Ok(Outcome::unsupported(
                "GSTR-3B table 4(C)",
                "the 4(B)(2) reversal is more than the credit left in a tax head; how the portal \
                 treats a negative net credit was not read",
            ));
        }
        Ok(Outcome::Value(net))
    }
}

impl Gstr3bWorking {
    /// The outward tax the return makes payable: the tax of table 3.1(a) plus the integrated tax
    /// and cess paid on zero-rated supplies in table 3.1(b) (IGST Act s.16(3)(b) as substituted by
    /// the Finance Act 2021). Tax under reverse charge (3.1(d)) is not in it.
    ///
    /// # Errors
    /// [`GstError`] when a sum overflows.
    pub fn outward_tax_payable(&self) -> Result<Gstr3bTaxAmounts, GstError> {
        add_amounts(self.outward_tax, self.zero_rated_tax)
    }

    /// Whether the credit notes, or the advances set against invoices, of the period take a figure
    /// of table 3.1(a) or 3.1(b) below zero
    /// (see [`NEGATIVE_3_1_FROM`]): the user enters it, as the portal fills zero.
    #[must_use]
    pub fn outward_below_zero(&self) -> bool {
        self.outward_taxable_value.is_negative()
            || self.zero_rated_value.is_negative()
            || has_negative(self.outward_tax)
            || has_negative(self.zero_rated_tax)
    }

    /// Whether the credit notes of the period take table 3.1(c) or 3.1(e) below zero. The portal
    /// fills zero there too, but no tax hangs on it, so the payment of tax is not affected.
    #[must_use]
    pub fn untaxed_below_zero(&self) -> bool {
        self.outward_nil_exempt_value.is_negative() || self.outward_non_gst_value.is_negative()
    }

    /// The comparison rows whose books and portal figures differ. Empty when no portal values
    /// were given or everything agrees.
    pub fn differences(&self) -> Vec<&ComparisonRow> {
        self.comparison
            .iter()
            .flatten()
            .filter(|row| !row.difference.is_zero())
            .collect()
    }
}

/// Returns the value of an `Outcome`, or leaves the function with the `Unsupported`.
macro_rules! supported {
    ($e:expr) => {
        match $e {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
    };
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "builds the Result<Outcome> every check returns, so callers can `return unsupported(..)`"
)]
fn unsupported<T>(
    what: impl Into<String>,
    reason: impl Into<String>,
) -> Result<Outcome<T>, GstError> {
    Ok(Outcome::unsupported(what, reason))
}

fn not_found(what: String) -> GstError {
    GstError::NotFound { what }
}

fn invalid(field: &str, reason: String) -> GstError {
    GstError::Invalid {
        field: field.to_owned(),
        reason,
    }
}

/// Unrounded tax per head, in exact rupees, summed over some lines of one voucher.
#[derive(Debug, Clone, Copy, Default)]
struct HeadSums {
    central: Decimal,
    state_ut: Decimal,
    integrated: Decimal,
    cess: Decimal,
}

impl HeadSums {
    fn add_line(&mut self, line: &LineTax) -> Result<(), GstError> {
        let state_ut = line
            .sgst
            .checked_add(line.utgst)
            .ok_or(MoneyError::Overflow)?;
        self.central = self
            .central
            .checked_add(line.cgst)
            .ok_or(MoneyError::Overflow)?;
        self.state_ut = self
            .state_ut
            .checked_add(state_ut)
            .ok_or(MoneyError::Overflow)?;
        self.integrated = self
            .integrated
            .checked_add(line.igst)
            .ok_or(MoneyError::Overflow)?;
        self.cess = self
            .cess
            .checked_add(line.cess)
            .ok_or(MoneyError::Overflow)?;
        Ok(())
    }

    /// Each head rounded once, half away from zero, to the paisa.
    fn rounded(&self) -> Result<Gstr3bTaxAmounts, GstError> {
        let round = |d: Decimal| round_rupees_to_paise(d, RoundingRule::HalfUpToPaise);
        Ok(Gstr3bTaxAmounts {
            integrated: round(self.integrated)?,
            central: round(self.central)?,
            state_ut: round(self.state_ut)?,
            cess: round(self.cess)?,
        })
    }
}

/// The tax of one voucher's taxed purchase lines by where GSTR-3B table 4 reports it, unrounded.
#[derive(Debug, Clone, Copy, Default)]
struct CreditSplit {
    /// `Eligible` lines: 4(A) and 4(C).
    eligible: HeadSums,
    /// Lines marked ineligible, or blocked under s.17(5): 4(A) and 4(B)(1).
    reversed: HeadSums,
    /// Every line that is not `Eligible`, as [`Gstr3bWorking::itc_not_claimable`] has it.
    not_claimable: HeadSums,
    /// Eligible and reversed lines together: the invoice's input tax in 4(A).
    in_4a: HeadSums,
    /// Lines with no input tax (no tax charged, or a supplier who cannot charge it).
    no_input_tax: HeadSums,
    /// Lines whose credit is not available under s.16(4) or the place of supply: in no row of
    /// 4(A) or 4(B), only 4(D)(2) (round s91).
    other_ineligible: HeadSums,
}

/// One voucher's credit, each head rounded once per figure.
struct RoundedCredit {
    eligible: Gstr3bTaxAmounts,
    reversed: Gstr3bTaxAmounts,
    not_claimable: Gstr3bTaxAmounts,
    /// Credit not available under s.16(4) or the place of supply: 4(D)(2) only.
    other_ineligible: Gstr3bTaxAmounts,
    /// Eligible and reversed lines rounded as one figure: the invoice's 4(A) credit.
    in_4a: Gstr3bTaxAmounts,
    /// Why table 4 cannot hold this voucher, when it cannot.
    table_4_issue: Option<Unsupported>,
}

impl CreditSplit {
    fn add(&mut self, eligibility: &ItcEligibility, line: &LineTax) -> Result<(), GstError> {
        match eligibility {
            ItcEligibility::Eligible => {
                self.eligible.add_line(line)?;
                self.in_4a.add_line(line)?;
            }
            // Circular 170/02/2022-GST para 4.3 B: s.17(5) credit is reversed in 4(B)(1); a line
            // the user marked is taken as such (module docs).
            ItcEligibility::Blocked { .. }
            | ItcEligibility::Ineligible {
                cause: IneligibleCause::Marked,
                ..
            } => {
                self.reversed.add_line(line)?;
                self.in_4a.add_line(line)?;
                self.not_claimable.add_line(line)?;
            }
            // Circular 170/02/2022-GST paras 4.3 A and F: credit lost to the s.16(4) limit or the
            // place of supply is not in 4(A) and is reported in 4(D)(2) only.
            ItcEligibility::Ineligible {
                cause: IneligibleCause::MarkedTimeLimit | IneligibleCause::MarkedPlaceOfSupply,
                ..
            } => self.add_other(line)?,
            ItcEligibility::Ineligible {
                cause:
                    IneligibleCause::NoTaxCharged
                    | IneligibleCause::SupplierRegistration
                    // never reached: GSTR-3B refuses a composition registration first
                    | IneligibleCause::CompositionRecipient,
                ..
            } => {
                self.no_input_tax.add_line(line)?;
                self.not_claimable.add_line(line)?;
            }
        }
        Ok(())
    }

    /// Credit that is in 4(D)(2) only: never claimable, never in 4(A) or 4(B).
    fn add_other(&mut self, line: &LineTax) -> Result<(), GstError> {
        self.other_ineligible.add_line(line)?;
        self.not_claimable.add_line(line)
    }

    fn rounded(&self, v: &Voucher) -> Result<RoundedCredit, GstError> {
        let eligible = self.eligible.rounded()?;
        let reversed = self.reversed.rounded()?;
        let in_4a = self.in_4a.rounded()?;
        let table_4_issue = if self.no_input_tax.rounded()? != Gstr3bTaxAmounts::default() {
            Some(Unsupported {
                what: "GSTR-3B table 4".to_owned(),
                reason: format!(
                    "{} has tax on a line whose credit the supplier's registration or the line's taxability rules out; that tax is in no row of table 4",
                    label(v)
                ),
            })
        } else if add_amounts(eligible, reversed)? != in_4a {
            Some(Unsupported {
                what: "GSTR-3B table 4".to_owned(),
                reason: format!(
                    "the tax of {} rounds differently as one figure than as its eligible and ineligible lines, and no rule says how the rounded tax is split between 4(B)(1) and 4(C)",
                    label(v)
                ),
            })
        } else {
            None
        };
        Ok(RoundedCredit {
            eligible,
            reversed,
            not_claimable: self.not_claimable.rounded()?,
            other_ineligible: self.other_ineligible.rounded()?,
            in_4a,
            table_4_issue,
        })
    }
}

pub(crate) fn sub_amounts(
    total: Gstr3bTaxAmounts,
    less: Gstr3bTaxAmounts,
) -> Result<Gstr3bTaxAmounts, GstError> {
    Ok(Gstr3bTaxAmounts {
        integrated: total.integrated.checked_sub(less.integrated)?,
        central: total.central.checked_sub(less.central)?,
        state_ut: total.state_ut.checked_sub(less.state_ut)?,
        cess: total.cess.checked_sub(less.cess)?,
    })
}

pub(crate) fn add_amounts(
    total: Gstr3bTaxAmounts,
    more: Gstr3bTaxAmounts,
) -> Result<Gstr3bTaxAmounts, GstError> {
    Ok(Gstr3bTaxAmounts {
        integrated: total.integrated.checked_add(more.integrated)?,
        central: total.central.checked_add(more.central)?,
        state_ut: total.state_ut.checked_add(more.state_ut)?,
        cess: total.cess.checked_add(more.cess)?,
    })
}

/// The credit that debit notes to suppliers take off table 4, by the same figures as a purchase.
#[derive(Default)]
struct DebitSums {
    eligible: Gstr3bTaxAmounts,
    in_4a: Gstr3bTaxAmounts,
    reversed: Gstr3bTaxAmounts,
    not_claimable: Gstr3bTaxAmounts,
    /// The notes with eligible credit, which are among the vouchers of 4(A)(5).
    vouchers: Vec<VoucherId>,
    /// Every debit note counted.
    counted: usize,
}

/// Sales and credit notes on which an operator pays the tax (table 3.1.1(ii)), so far.
#[derive(Default)]
struct OperatorPays {
    value: Paise,
    tax: Gstr3bTaxAmounts,
    note_value: Paise,
    note_tax: Gstr3bTaxAmounts,
    vouchers: Vec<VoucherId>,
    /// The sales and notes counted, to check that GSTR-1 places them in Table 14(b) too.
    counted: Vec<VoucherId>,
}

/// What the loop over the vouchers has gathered so far.
#[derive(Default)]
struct Totals {
    /// Supplies on which an e-commerce operator pays the tax under s.9(5).
    operator_pays: OperatorPays,
    outward_taxable_value: Paise,
    outward_tax: Gstr3bTaxAmounts,
    outward_vouchers: Vec<VoucherId>,
    outward_nil_exempt_value: Paise,
    outward_non_gst_value: Paise,
    other_outward_vouchers: Vec<VoucherId>,
    zero_rated_value: Paise,
    zero_rated_tax: Gstr3bTaxAmounts,
    zero_rated_vouchers: Vec<VoucherId>,
    /// Credit notes on SEZ and export supplies, which reduce 3.1(b) (round s82).
    zero_note_value: Paise,
    zero_note_tax: Gstr3bTaxAmounts,
    zero_note_vouchers: Vec<VoucherId>,
    /// Ordinary credit notes, which reduce 3.1(a) (round s83).
    note_value: Paise,
    note_tax: Gstr3bTaxAmounts,
    note_vouchers: Vec<VoucherId>,
    /// The exempt and nil-rated, and the non-GST, lines of credit notes, which reduce 3.1(c) and
    /// 3.1(e) (round s111).
    nil_exempt_notes: Paise,
    non_gst_notes: Paise,
    /// Table 3.2 rows the ordinary credit notes reduce: taxable value and IGST.
    inter_state_notes: BTreeMap<(InterStateRecipient, StateCode), (Paise, Paise)>,
    /// Every credit note counted, to check that GSTR-1 places it too.
    counted_notes: Vec<VoucherId>,
    itc_all_other: Gstr3bTaxAmounts,
    itc_vouchers: Vec<VoucherId>,
    itc_not_claimable: Gstr3bTaxAmounts,
    itc_permanent_reversal: Gstr3bTaxAmounts,
    itc_available_all_other: Gstr3bTaxAmounts,
    /// Credit not available under s.16(4) or the place of supply: table 4(D)(2) (round s91).
    itc_other_ineligible: Gstr3bTaxAmounts,
    /// Debit notes to suppliers (purchase returns and price cuts), which come off 4(A)(5)
    /// (round s84).
    debit: DebitSums,
    /// The first line that cannot be placed in a row of table 4: table 4 is `Unsupported`.
    table_4_unsupported: Option<Unsupported>,
    reverse_charge_purchases: Vec<VoucherId>,
    inward_rc: InwardReverseCharge,
    itc_rc: ItcReverseCharge,
    /// The first reverse-charge purchase that could not be decided: both tables are `Unsupported`.
    rc_unsupported: Option<Unsupported>,
    /// The first reverse-charge credit that could not be decided: 4(A)(3) is `Unsupported`.
    itc_rc_unsupported: Option<Unsupported>,
    /// Table 3.2 so far: taxable value and IGST by recipient kind and place of supply.
    inter_state: BTreeMap<(InterStateRecipient, StateCode), (Paise, Paise)>,
    /// The first sale whose table 3.2 position could not be read: 3.2 is `Unsupported`.
    inter_state_unsupported: Option<Unsupported>,
    inward_exempt: InwardExemptSupplies,
}

/// Where the working is built: the books, the period and the pack.
struct Scope<'a> {
    books: &'a Books,
    period: Period,
    pack: &'a RulePack,
    facts: &'a ReturnFacts,
}

/// Builds the GSTR-3B working of `gstin` for `period` (see the module docs for what is worked
/// out and what is `Unsupported`).
///
/// `portal` holds the user's figures from the GST portal; when given, the working carries a
/// comparison column and [`Gstr3bWorking::differences`] lists what does not agree.
///
/// # Errors
/// See the module docs: [`GstError::NotFound`], [`GstError::Invalid`], [`GstError::Pack`] (from a
/// malformed pack entry) and [`GstError::Money`].
pub fn build_gstr3b(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    pack: &RulePack,
    portal: Option<&Gstr3bPortalValues>,
) -> Result<Outcome<Gstr3bWorking>, GstError> {
    build_gstr3b_with_cycle(books, gstin, period, pack, portal, None)
}

/// As [`build_gstr3b`], with the company's filing frequency: table 4(B)(2) is then the Rule
/// 37(1) reversal of the period ([`crate::rule37_period`]). With `None` it is `Unsupported`
/// ([`build_gstr3b`] gives none).
///
/// # Errors
/// As [`build_gstr3b`].
pub fn build_gstr3b_with_cycle(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    pack: &RulePack,
    portal: Option<&Gstr3bPortalValues>,
    cycle: Option<ReturnCycle>,
) -> Result<Outcome<Gstr3bWorking>, GstError> {
    let facts = ReturnFacts::with_cycle(cycle);
    build_gstr3b_with_facts(books, gstin, period, pack, portal, &facts)
}

/// As [`build_gstr3b_with_cycle`], with everything the company records about its returns: the
/// annual returns and filed returns decide the time limits of s.16(4) and s.34(2).
///
/// # Errors
/// As [`build_gstr3b`].
pub fn build_gstr3b_with_facts(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    pack: &RulePack,
    portal: Option<&Gstr3bPortalValues>,
    facts: &ReturnFacts,
) -> Result<Outcome<Gstr3bWorking>, GstError> {
    let view = supported!(books_for_return(books, gstin, period, "GSTR-3B")?);
    let books = view.as_ref();
    supported!(check_registration(books, gstin, period)?);
    let scope = Scope {
        books,
        period,
        pack,
        facts,
    };
    let mut totals = Totals::default();
    for voucher in books.vouchers.values() {
        supported!(add_voucher(&scope, voucher, &mut totals)?);
    }
    supported!(check_notes_placed(&scope, gstin, &totals)?);
    supported!(check_operator_placed(&scope, gstin, &totals.operator_pays)?);
    supported!(net_debit_notes(&mut totals)?);
    supported!(net_zero_rated_notes(period, &mut totals)?);
    supported!(net_ordinary_notes(period, &mut totals)?);
    supported!(net_untaxed_notes(period, &mut totals)?);
    supported!(add_advances(&scope, gstin, &mut totals)?);
    let mut working = Gstr3bWorking {
        gstin: gstin.clone(),
        period,
        pack_version: pack.version().to_owned(),
        outward_taxable_value: totals.outward_taxable_value,
        outward_tax: totals.outward_tax,
        outward_vouchers: totals.outward_vouchers,
        itc_all_other: totals.itc_all_other,
        itc_vouchers: totals.itc_vouchers,
        itc_not_claimable: totals.itc_not_claimable,
        itc_permanent_reversal: totals.itc_permanent_reversal,
        itc_available_all_other: totals.itc_available_all_other,
        itc_table_4: Outcome::unsupported("GSTR-3B table 4", "not yet worked out"),
        outward_nil_exempt_value: totals.outward_nil_exempt_value,
        outward_non_gst_value: totals.outward_non_gst_value,
        other_outward_vouchers: totals.other_outward_vouchers,
        zero_rated_value: totals.zero_rated_value,
        zero_rated_tax: totals.zero_rated_tax,
        zero_rated_vouchers: totals.zero_rated_vouchers,
        inter_state_supplies: inter_state(totals.inter_state_unsupported, totals.inter_state),
        inward_exempt: totals.inward_exempt,
        reverse_charge_purchases: totals.reverse_charge_purchases,
        inward_reverse_charge: match &totals.rc_unsupported {
            Some(u) => Outcome::Unsupported(u.clone()),
            None => Outcome::Value(totals.inward_rc),
        },
        itc_reverse_charge: match totals.rc_unsupported.or(totals.itc_rc_unsupported) {
            Some(u) => Outcome::Unsupported(u),
            None => Outcome::Value(totals.itc_rc),
        },
        ecommerce_pays: net_operator_pays(period, &totals.operator_pays)?,
        comparison: None,
    };
    let (unplaced, other) = (totals.table_4_unsupported, totals.itc_other_ineligible);
    working.itc_table_4 = table_4(&working, unplaced, other)?;
    if let Outcome::Value(t) = &mut working.itc_table_4 {
        let r = rule37_in_period_with_facts(books, gstin, period, pack, facts)?;
        t.reversed_rule_37 = r.reversed;
        t.reclaimable = r.reclaimable;
        let adjusted = adjustments_in_period(books, period)?;
        working.itc_table_4 = apply_adjustments(working.itc_table_4.clone(), adjusted)?;
    }
    if let Some(portal) = portal {
        working.comparison = Some(compare(&working, portal)?);
    }
    Ok(Outcome::Value(working))
}

/// Table 3.1(d) of `period` alone, for GSTR-9 row 4G. A month whose credit notes are more than its
/// sales, or whose debit notes are more than its purchases, has no figure for 3.1(a) or 4(A)(5) and
/// [`build_gstr3b_with_facts`] refuses it, but the reverse charge of that month does not depend on
/// either.
///
/// # Errors
/// As [`build_gstr3b`].
pub(crate) fn reverse_charge_of_period(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    pack: &RulePack,
    facts: &ReturnFacts,
) -> Result<Outcome<InwardReverseCharge>, GstError> {
    let view = supported!(registration_books(books, gstin)?);
    let books = view.as_ref();
    supported!(check_registration(books, gstin, period)?);
    let scope = Scope {
        books,
        period,
        pack,
        facts,
    };
    let mut totals = Totals::default();
    for voucher in books.vouchers.values() {
        supported!(add_voucher(&scope, voucher, &mut totals)?);
    }
    Ok(match totals.rc_unsupported {
        Some(u) => Outcome::Unsupported(u),
        None => Outcome::Value(totals.inward_rc),
    })
}

/// Table 3.2 from the sums by recipient kind and place of supply, or why it cannot be read.
fn inter_state(
    unsupported: Option<Unsupported>,
    sums: BTreeMap<(InterStateRecipient, StateCode), (Paise, Paise)>,
) -> Outcome<Vec<InterStateSupply>> {
    if let Some(u) = unsupported {
        return Outcome::Unsupported(u);
    }
    Outcome::Value(
        sums.into_iter()
            .map(
                |((recipient, place_of_supply), (taxable_value, igst))| InterStateSupply {
                    recipient,
                    place_of_supply,
                    taxable_value,
                    igst,
                },
            )
            .collect(),
    )
}

/// Table 4 with the journal adjustments of the period: the reclaim is added to 4(A)(5) (and is
/// shown again in 4(D)(1)), the reversal is in 4(B)(2), and a Rule 42 reversal is in 4(B)(1); all move 4(C). `Unsupported` when the
/// adjustments cannot be read or a reclaim is too large, and when the reversal is more than the
/// credit left in a head (no page read says how the portal treats a negative 4(C)).
fn apply_adjustments(
    table: Outcome<ItcTable4>,
    adjusted: Outcome<AdjustmentsInPeriod>,
) -> Result<Outcome<ItcTable4>, GstError> {
    let mut t = match table {
        Outcome::Value(t) => t,
        other @ Outcome::Unsupported(_) => return Ok(other),
    };
    let sums = match adjusted {
        Outcome::Value(sums) => sums,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    if sums == AdjustmentsInPeriod::default() {
        return Ok(Outcome::Value(t));
    }
    t.reversed_other = sums.reversed;
    t.reclaimed = sums.reclaimed;
    // A Rule 42 reversal is permanent: it is in 4(B)(1) with the s.17(5) credit (Circular
    // 170/02/2022-GST para 4.3 B), not in 4(B)(2).
    t.reversed_permanently = add_amounts(t.reversed_permanently, sums.reversed_rule_42)?;
    t.net_before_4b2 = sub_amounts(
        sub_amounts(
            add_amounts(t.net_before_4b2, sums.reclaimed)?,
            sums.reversed,
        )?,
        sums.reversed_rule_42,
    )?;
    if has_negative(t.net_before_4b2) {
        return Ok(Outcome::unsupported(
            crate::itc_adjustment::ADJUSTMENT_WHAT,
            "table 4(C): the input credit reversed by journals in this return is more than the credit left in a tax head; \
             how the portal treats a negative net credit was not read",
        ));
    }
    Ok(Outcome::Value(t))
}

/// The registration files GSTR-3B for the period. `books` are one registration's
/// ([`crate::registration::registration_books`]); books that still hold several are refused.
pub(crate) fn check_registration(
    books: &Books,
    gstin: &Gstin,
    period: Period,
) -> Result<Outcome<()>, GstError> {
    let company = &books.company;
    let registration = company
        .registrations
        .iter()
        .find(|r| r.gstin == *gstin)
        .ok_or_else(|| {
            not_found("a GST registration of the company with the given GSTIN".to_owned())
        })?;
    if !company.features.gst {
        return unsupported(
            "GSTR-3B working",
            "GST is not enabled for this company; enable it in the company features",
        );
    }
    if company.registrations.len() > 1 {
        return unsupported(
            "GSTR-3B working for a company with several registrations",
            "vouchers are not tied to one GSTIN, so the figures of one registration cannot be told apart",
        );
    }
    if let Outcome::Unsupported(u) = crate::registration_type::regular_over(
        registration,
        period,
        "GSTR-3B working",
        "composition taxpayers do not file GSTR-3B",
    ) {
        return Ok(Outcome::Unsupported(u));
    }
    if registration.effective_from > period.to() {
        return unsupported(
            "GSTR-3B working before the registration",
            format!(
                "the registration is effective from {}, after the period ends on {}",
                registration.effective_from,
                period.to()
            ),
        );
    }
    Ok(Outcome::Value(()))
}

/// The time of supply taken from the voucher: its `supply_date`, else its date. A payment dated
/// before the invoice can move the time of supply, which this module does not decide.
fn time_of_supply(v: &Voucher) -> Outcome<Date> {
    match (v.rare.supply_date, v.rare.payment_date) {
        (Some(d), Some(_) | None) => Outcome::Value(d),
        (None, Some(p)) if p < v.date => Outcome::unsupported(
            "time of supply with a payment dated before the invoice",
            "set the supply date explicitly; the time-of-supply rules are not applied here",
        ),
        (None, Some(_) | None) => Outcome::Value(v.date),
    }
}

/// `true` when any of the voucher's dates falls in the period.
fn touches_period(v: &Voucher, period: Period) -> bool {
    period.contains(v.date)
        || v.rare.supply_date.is_some_and(|d| period.contains(d))
        || v.rare.payment_date.is_some_and(|d| period.contains(d))
}

fn add_voucher(
    scope: &Scope<'_>,
    v: &Voucher,
    totals: &mut Totals,
) -> Result<Outcome<()>, GstError> {
    match v.status {
        VoucherStatus::Optional | VoucherStatus::Cancelled => return Ok(Outcome::Value(())),
        VoucherStatus::Regular | VoucherStatus::PostDated => {}
    }
    let voucher_type = scope
        .books
        .masters
        .voucher_types
        .get(&v.type_id)
        .ok_or_else(|| not_found(format!("voucher type {}", v.type_id.0)))?;
    // A purchase decides its own period (its reverse-charge time of supply can be after the
    // voucher date); every other voucher must touch the period.
    if voucher_type.base != BaseVoucherKind::Purchase && !touches_period(v, scope.period) {
        return Ok(Outcome::Value(()));
    }
    match voucher_type.base {
        BaseVoucherKind::Sales => add_sales(scope, v, totals),
        BaseVoucherKind::Purchase => add_purchase(scope, v, totals),
        BaseVoucherKind::CreditNote => add_credit_note(scope, v, totals),
        BaseVoucherKind::DebitNote if v.rare.customer_debit_note => {
            add_customer_debit_note(scope, v, totals)
        }
        BaseVoucherKind::DebitNote => add_debit_note(scope, v, totals),
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Receipt => check_no_stray_supply(scope, v, voucher_type.base),
        BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => Ok(Outcome::Value(())),
    }
}

/// A journal, receipt, payment or contra adds nothing to the working. One dated in the period that
/// posts what looks like an outward supply makes it `Unsupported`, naming the voucher, as GSTR-1
/// does ([`crate::stray_outward`], round s110): table 3.1(a) would be short of it.
fn check_no_stray_supply(
    scope: &Scope<'_>,
    v: &Voucher,
    base: BaseVoucherKind,
) -> Result<Outcome<()>, GstError> {
    if !scope.period.contains(v.date) {
        return Ok(Outcome::Value(()));
    }
    match stray_outward(v, base, &scope.books.masters)? {
        Some(reason) => unsupported("GSTR-3B", format!("{}: {reason}", label(v))),
        None => Ok(Outcome::Value(())),
    }
}

/// Table 3.1(a) with the tax on advances: the advance received in the period and not invoiced in
/// it is added (GSTR-1 Table 11A), the part of an earlier advance set against an invoice of the
/// period is taken off (Table 11B), because the invoice carries its full tax
/// ([`crate::advance_book`]). `Unsupported` while an advance entry of the period cannot be worked
/// out, naming it. A net below zero, such as an inter-State advance set against an intra-State
/// invoice (its integrated tax comes off, the invoice adds central and State tax), is given as it
/// is from September 2024 ([`NEGATIVE_3_1_FROM`]; "Value of Taxable Supplies = ... - value of
/// advances adjusted against invoices", FORM GSTR-3B instruction 1) and refused before. Before the October 2025
/// return period an inter-State advance is also in Table 3.2, which is then refused.
fn add_advances(
    scope: &Scope<'_>,
    gstin: &Gstin,
    totals: &mut Totals,
) -> Result<Outcome<()>, GstError> {
    let tables = advance_tables(scope.books, gstin, scope.period, scope.pack)?;
    if let Some(u) = tables.refusal("tax on an advance received") {
        return Ok(Outcome::Unsupported(u));
    }
    if tables.received.is_empty() && tables.adjusted.is_empty() {
        return Ok(Outcome::Value(()));
    }
    let heads = |row: &AdvanceRow| Gstr3bTaxAmounts {
        integrated: row.tax.integrated,
        central: row.tax.central,
        state_ut: row.tax.state_ut,
        cess: Paise::ZERO,
    };
    for row in &tables.received {
        totals.outward_taxable_value = totals.outward_taxable_value.checked_add(row.taxable)?;
        totals.outward_tax = add_amounts(totals.outward_tax, heads(row))?;
    }
    for row in &tables.adjusted {
        totals.outward_taxable_value = totals.outward_taxable_value.checked_sub(row.taxable)?;
        totals.outward_tax = sub_amounts(totals.outward_tax, heads(row))?;
    }
    totals
        .outward_vouchers
        .extend(tables.received_vouchers.iter().copied());
    let below_zero = totals.outward_taxable_value.is_negative() || has_negative(totals.outward_tax);
    if below_zero && !tables.adjusted.is_empty() && scope.period.from() < NEGATIVE_3_1_FROM {
        return unsupported(
            "tax on an advance received",
            "the advances set against invoices of the period are more than the supplies and advances of the period, so table 3.1(a) would be below zero; the portal took no such figure before September 2024, and what it carried forward was not read",
        );
    }
    let inter = tables
        .received
        .iter()
        .chain(&tables.adjusted)
        .any(|r| r.inter);
    if inter
        && scope.period.from() < ADVANCES_OUT_OF_3_2_FROM
        && totals.inter_state_unsupported.is_none()
    {
        totals.inter_state_unsupported = Some(Unsupported {
            what: "GSTR-3B table 3.2".to_owned(),
            reason: "an inter-State advance of the period is also in table 3.2 until the October 2025 return period, and its place and recipient type are not worked out".to_owned(),
        });
    }
    Ok(Outcome::Value(()))
}

/// First day of the first return period in which advances no longer fill Table 3.2 (GSTR-3B user
/// guide, <https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm>, read 2026-12-20).
const ADVANCES_OUT_OF_3_2_FROM: Date = time::macros::date!(2025 - 10 - 01);

/// The positions (in `inventory_lines` for item invoices, in `ledger_lines` for accounting
/// invoices) of the lines G4 taxes, in the order of [`GstBreakup::lines`].
fn line_positions(v: &Voucher, masters: &Masters) -> Result<Vec<usize>, GstError> {
    match v.mode {
        VoucherMode::ItemInvoice => Ok((0..v.inventory_lines.len()).collect()),
        VoucherMode::AccountingInvoice => {
            let mut positions = Vec::new();
            for (position, line) in v.ledger_lines.iter().enumerate() {
                let ledger = masters
                    .ledgers
                    .get(&line.ledger)
                    .ok_or_else(|| not_found(format!("ledger {}", line.ledger.0)))?;
                if ledger.gst.is_some() {
                    positions.push(position);
                }
            }
            Ok(positions)
        }
        VoucherMode::AsVoucher => Ok(Vec::new()),
    }
}

/// Checks that G4's line `line_tax` is the line at `position` of the voucher.
fn check_source(v: &Voucher, position: usize, line_tax: &LineTax) -> Result<(), GstError> {
    let matches = match (v.mode, line_tax.source) {
        (VoucherMode::ItemInvoice, LineSource::Inventory { index }) => index == position,
        (VoucherMode::AccountingInvoice, LineSource::Ledger { ledger }) => v
            .ledger_lines
            .get(position)
            .is_some_and(|l| l.ledger == ledger),
        (VoucherMode::ItemInvoice, LineSource::Ledger { .. })
        | (VoucherMode::AccountingInvoice, LineSource::Inventory { .. })
        | (VoucherMode::AsVoucher, LineSource::Inventory { .. } | LineSource::Ledger { .. }) => {
            false
        }
    };
    if matches {
        Ok(())
    } else {
        Err(invalid(
            "voucher lines",
            format!(
                "the tax lines of {} do not line up with its lines; the working cannot attribute tax",
                label(v)
            ),
        ))
    }
}

/// The voucher's tax breakup and the rule set of its time of supply.
struct Priced {
    rules: RuleSet,
    breakup: GstBreakup,
    positions: Vec<usize>,
}

fn price(scope: &Scope<'_>, v: &Voucher) -> Result<Outcome<Priced>, GstError> {
    let _ = supported!(time_of_supply(v));
    let masters = &scope.books.masters;
    let rules = supported!(scope.pack.for_time_of_supply(masters.rate_day(v)));
    let breakup = supported!(compute_voucher_tax(
        v,
        masters,
        &rules,
        &scope.books.company
    )?);
    // A voucher whose posted tax (imported or pulled, round s78) or saved tax (its masters were
    // changed afterwards, round s110) differs from the computed one cannot be counted: the working
    // names it rather than show a figure that neither the books nor GSTR-1 hold.
    let charged = crate::posted_tax::charged_breakup(scope.books, v, &breakup)?;
    if let Some(d) = crate::posted_tax::posted_tax_difference(v, masters, &charged)? {
        return Ok(Outcome::Unsupported(Unsupported {
            what: "GSTR-3B".to_owned(),
            reason: format!("{}: {}; it is not counted", label(v), d.describe()),
        }));
    }
    if let Some(why) = crate::untaxed_supply::untaxed_supply(v, masters, &charged)? {
        return unsupported("GSTR-3B", format!("{}: {why}", label(v)));
    }
    if let Some(d) = crate::posted_tax::stored_tax_difference(v, &charged)? {
        return Ok(Outcome::Unsupported(Unsupported {
            what: "GSTR-3B".to_owned(),
            reason: format!("{}: {}", label(v), d.describe_stored()),
        }));
    }
    let positions = line_positions(v, masters)?;
    if positions.len() != breakup.lines.len() {
        return Err(invalid(
            "voucher lines",
            format!(
                "{} has {} taxed lines but {} lines were expected",
                label(v),
                breakup.lines.len(),
                positions.len()
            ),
        ));
    }
    for (position, line_tax) in positions.iter().zip(&breakup.lines) {
        check_source(v, *position, line_tax)?;
    }
    Ok(Outcome::Value(Priced {
        rules,
        breakup,
        positions,
    }))
}

/// The error for a sales line whose classification and tax disagree.
fn disagree(v: &Voucher) -> GstError {
    invalid(
        "voucher lines",
        format!(
            "the classification and the tax of a line of {} disagree",
            label(v)
        ),
    )
}

fn add_sales(scope: &Scope<'_>, v: &Voucher, totals: &mut Totals) -> Result<Outcome<()>, GstError> {
    let tos = supported!(time_of_supply(v));
    if !scope.period.contains(tos) {
        return Ok(Outcome::Value(()));
    }
    if v.reverse_charge {
        return unsupported(
            "outward supply under reverse charge",
            format!("{} is marked reverse charge; not worked out", label(v)),
        );
    }
    let priced = supported!(price(scope, v)?);
    let masters = &scope.books.masters;
    let mut taxable = Paise::ZERO;
    let mut heads = HeadSums::default();
    let mut nil_exempt = Paise::ZERO;
    let mut non_gst = Paise::ZERO;
    let mut zero_value = Paise::ZERO;
    let mut zero_heads = HeadSums::default();
    for (position, line_tax) in priced.positions.iter().zip(&priced.breakup.lines) {
        let kind = supported!(classify_line(v, *position, masters, &priced.rules)?);
        let expected = match kind {
            SupplyKind::Taxable | SupplyKind::DeemedExport => Taxability::Taxable,
            SupplyKind::Exempt => Taxability::Exempt,
            SupplyKind::NilRated => Taxability::NilRated,
            SupplyKind::NonGst => Taxability::NonGst,
            // table 3.1(b): GSTR-1 tables 6A and 6B
            SupplyKind::ExportWithPayment
            | SupplyKind::ExportUnderLut
            | SupplyKind::SezWithPayment
            | SupplyKind::SezUnderLut => {
                // An exempt or nil-rated line is zero-rated too (module `classify`).
                if line_tax.taxability == Taxability::NonGst {
                    return Err(disagree(v));
                }
                zero_value = zero_value.checked_add(line_tax.taxable)?;
                zero_heads.add_line(line_tax)?;
                continue;
            }
            SupplyKind::Advance => {
                return unsupported(
                    format!("a {kind:?} line in GSTR-3B"),
                    format!(
                        "{} has an advance line; tax on advances is not worked out",
                        label(v)
                    ),
                );
            }
        };
        if line_tax.taxability != expected {
            return Err(disagree(v));
        }
        match expected {
            Taxability::Taxable => {
                taxable = taxable.checked_add(line_tax.taxable)?;
                heads.add_line(line_tax)?;
            }
            Taxability::Exempt | Taxability::NilRated => {
                nil_exempt = nil_exempt.checked_add(line_tax.taxable)?;
            }
            Taxability::NonGst => non_gst = non_gst.checked_add(line_tax.taxable)?,
        }
    }
    if let Some(supply) = v.rare.ecommerce
        && supply.section == EcommerceSection::Pays95
    {
        let rest = [nil_exempt, non_gst, zero_value];
        return add_operator_sale(v, taxable, &heads, rest, &mut totals.operator_pays);
    }
    add_zero_rated(totals, v.id, zero_value, &zero_heads)?;
    if !nil_exempt.is_zero() || !non_gst.is_zero() {
        totals.outward_nil_exempt_value =
            totals.outward_nil_exempt_value.checked_add(nil_exempt)?;
        totals.outward_non_gst_value = totals.outward_non_gst_value.checked_add(non_gst)?;
        totals.other_outward_vouchers.push(v.id);
    }
    if !taxable.is_zero() {
        add_taxable(scope, v, (taxable, &heads), &priced, totals)?;
    }
    Ok(Outcome::Value(()))
}

/// A sale's taxable lines into table 3.1(a), and 3.2 when the sale is inter-State.
fn add_taxable(
    scope: &Scope<'_>,
    v: &Voucher,
    (taxable, heads): (Paise, &HeadSums),
    priced: &Priced,
    totals: &mut Totals,
) -> Result<(), GstError> {
    let rounded = heads.rounded()?;
    totals.outward_taxable_value = totals.outward_taxable_value.checked_add(taxable)?;
    totals.outward_tax = add_amounts(totals.outward_tax, rounded)?;
    totals.outward_vouchers.push(v.id);
    if matches!(priced.breakup.heads, TaxHeads::Igst) {
        add_inter_state(scope, v, taxable, rounded.integrated, totals)?;
    }
    Ok(())
}

/// A sale on which the operator pays the tax under s.9(5): its taxable value and tax go to table
/// 3.1.1(ii) only, never 3.1(a) or 3.2 (the GSTR-3B advisory on s.9(5) supplies, read 2026-12-20,
/// <https://tutorial.gst.gov.in/downloads/news/gstr_3b_sec_9_5_advisory_19_07_22.pdf>). A line that
/// is not taxable has no place there, so the whole working is `Unsupported`, naming the sale.
fn add_operator_sale(
    v: &Voucher,
    taxable: Paise,
    heads: &HeadSums,
    other_values: [Paise; 3],
    pays: &mut OperatorPays,
) -> Result<Outcome<()>, GstError> {
    if other_values.iter().any(|p| !p.is_zero()) {
        return unsupported(
            "GSTR-3B table 3.1.1(ii)",
            format!(
                "{} is a sale on which the e-commerce operator pays the tax, with a line that is not taxable (exempt, nil-rated, non-GST or zero rated); no source says where its other lines go, so it is not counted and no figure is shown",
                label(v)
            ),
        );
    }
    pays.value = pays.value.checked_add(taxable)?;
    pays.tax = add_amounts(pays.tax, heads.rounded()?)?;
    pays.vouchers.push(v.id);
    pays.counted.push(v.id);
    Ok(Outcome::Value(()))
}

/// Table 3.1.1(ii) net of the credit notes. A figure below zero is given as it is from September
/// 2024: "From September,2024 onwards taxpayer can enter the negative values in each cell"
/// (portal manual, step 8.2(b) on row 3.1.1(ii); the page and the date read are at
/// [`NEGATIVE_3_1_FROM`]). Before, it is `Unsupported`.
fn net_operator_pays(
    period: Period,
    pays: &OperatorPays,
) -> Result<Outcome<EcommercePays>, GstError> {
    let value = pays.value.checked_sub(pays.note_value)?;
    let tax = sub_amounts(pays.tax, pays.note_tax)?;
    let below_zero = [value, tax.integrated, tax.central, tax.state_ut, tax.cess]
        .iter()
        .any(|p| p.is_negative());
    if below_zero && period.from() < NEGATIVE_3_1_FROM {
        return Ok(Outcome::unsupported(
            "GSTR-3B table 3.1.1(ii)",
            "the credit notes of this period on sales through an e-commerce operator are more than the sales of it, so a figure would be below zero, which the portal took only from September 2024",
        ));
    }
    let mut vouchers = pays.vouchers.clone();
    vouchers.sort_unstable();
    Ok(Outcome::Value(EcommercePays {
        taxable_value: value,
        tax,
        vouchers,
    }))
}

/// Checks that GSTR-1 of the period places every sale and note counted in 3.1.1(ii) in Table
/// 14(b), so that the two agree. `Unsupported` naming the voucher otherwise.
fn check_operator_placed(
    scope: &Scope<'_>,
    gstin: &Gstin,
    pays: &OperatorPays,
) -> Result<Outcome<()>, GstError> {
    if pays.counted.is_empty() {
        return Ok(Outcome::Value(()));
    }
    let found = first_unplaced_note(scope.books, gstin, scope.period, scope.pack, &pays.counted)?;
    match supported!(found) {
        Some((id, reason)) => {
            let name = scope
                .books
                .vouchers
                .get(&id)
                .map_or_else(|| "a voucher no longer in the books".to_owned(), label);
            unsupported(
                "GSTR-3B table 3.1.1(ii)",
                format!(
                    "{name}: GSTR-1 does not place it in Table 14 ({reason}); it is not counted, so no figure is shown"
                ),
            )
        }
        None => Ok(Outcome::Value(())),
    }
}

/// Where a credit note's line belongs in GSTR-3B.
enum NoteLine {
    /// A taxable or deemed export line: table 3.1(a) (and 3.2).
    Ordinary,
    /// A line on a supply to an SEZ or an export: table 3.1(b), of this nature.
    ZeroRated(ZeroRatedNote),
    /// An exempt or nil-rated line: it comes off table 3.1(c) (module `gstr1::nil_notes`).
    NilExempt,
    /// A non-GST line: it comes off table 3.1(e), likewise.
    NonGst,
    /// An advance line: GSTR-1 places no note like it.
    Unplaced,
}

/// The place of a credit note's line, by the kind of supply it reverses.
fn note_line(kind: SupplyKind) -> NoteLine {
    match kind {
        SupplyKind::Taxable | SupplyKind::DeemedExport => NoteLine::Ordinary,
        SupplyKind::SezWithPayment => NoteLine::ZeroRated(ZeroRatedNote {
            sez: true,
            with_payment: true,
        }),
        SupplyKind::SezUnderLut => NoteLine::ZeroRated(ZeroRatedNote {
            sez: true,
            with_payment: false,
        }),
        SupplyKind::ExportWithPayment => NoteLine::ZeroRated(ZeroRatedNote {
            sez: false,
            with_payment: true,
        }),
        SupplyKind::ExportUnderLut => NoteLine::ZeroRated(ZeroRatedNote {
            sez: false,
            with_payment: false,
        }),
        SupplyKind::Exempt | SupplyKind::NilRated => NoteLine::NilExempt,
        SupplyKind::NonGst => NoteLine::NonGst,
        SupplyKind::Advance => NoteLine::Unplaced,
    }
}

/// A credit note GSTR-3B does not count: the whole working is `Unsupported`, naming the note and
/// what to change.
fn credit_note_refused<T>(v: &Voucher, why: &str) -> Result<Outcome<T>, GstError> {
    unsupported(
        "CreditNote in a GSTR-3B period",
        format!(
            "{} {why}; it is not counted, so no figure is shown",
            label(v)
        ),
    )
}

/// What a credit note's lines add up to, by where they go.
#[derive(Default)]
struct NoteScan {
    ordinary: bool,
    ordinary_value: Paise,
    ordinary_heads: HeadSums,
    zero_nature: Option<ZeroRatedNote>,
    zero_value: Paise,
    zero_heads: HeadSums,
    /// Exempt and nil-rated lines (3.1(c)).
    nil_exempt: Paise,
    /// Non-GST lines (3.1(e)).
    non_gst: Paise,
}

/// Reads the lines of a credit note. `Unsupported` for a line GSTR-1 cannot place, or lines of
/// two places.
fn scan_note(
    scope: &Scope<'_>,
    v: &Voucher,
    priced: &Priced,
) -> Result<Outcome<NoteScan>, GstError> {
    let masters = &scope.books.masters;
    let mut scan = NoteScan::default();
    for (position, line_tax) in priced.positions.iter().zip(&priced.breakup.lines) {
        let kind = supported!(classify_line(v, *position, masters, &priced.rules)?);
        match note_line(kind) {
            NoteLine::Unplaced => {
                return credit_note_refused(
                    v,
                    "has an advance line, and GSTR-1 places no credit note like that",
                );
            }
            NoteLine::NilExempt => {
                scan.nil_exempt = scan.nil_exempt.checked_add(line_tax.taxable)?;
            }
            NoteLine::NonGst => scan.non_gst = scan.non_gst.checked_add(line_tax.taxable)?,
            NoteLine::Ordinary => {
                if line_tax.taxability != Taxability::Taxable {
                    return Err(disagree(v));
                }
                scan.ordinary = true;
                scan.ordinary_value = scan.ordinary_value.checked_add(line_tax.taxable)?;
                scan.ordinary_heads.add_line(line_tax)?;
            }
            NoteLine::ZeroRated(this) => {
                if scan.zero_nature.is_some_and(|n| n != this) {
                    return mixed_note(v);
                }
                if line_tax.taxability == Taxability::NonGst {
                    return Err(disagree(v));
                }
                scan.zero_nature = Some(this);
                scan.zero_value = scan.zero_value.checked_add(line_tax.taxable)?;
                scan.zero_heads.add_line(line_tax)?;
            }
        }
    }
    if scan.ordinary && scan.zero_nature.is_some() {
        return mixed_note(v);
    }
    let untaxed = !scan.nil_exempt.is_zero() || !scan.non_gst.is_zero();
    if untaxed && scan.zero_nature.is_some() {
        return mixed_note(v);
    }
    if !scan.ordinary && scan.zero_nature.is_none() && !untaxed {
        return credit_note_refused(v, "has no line with a value");
    }
    Ok(Outcome::Value(scan))
}

fn mixed_note<T>(v: &Voucher) -> Result<Outcome<T>, GstError> {
    credit_note_refused(
        v,
        "has lines of different kinds of supply (ordinary, SEZ and export lines together), which GSTR-1 does not place; enter one credit note for each kind of supply",
    )
}

/// The financial year (April to March) a date is in, as the calendar year it starts in.
fn fy_start_year(d: Date) -> i32 {
    if u8::from(d.month()) >= 4 {
        d.year()
    } else {
        d.year() - 1
    }
}

/// CGST Act s.34(2) (see [`credit_note_timing`]): a credit note on an invoice of an earlier
/// financial year reduces tax only if declared by the thirtieth day of November following the end
/// of that year, in the return of the month it is issued. Within a financial year no limit can
/// have passed. The annual return of the invoice's year ends the time earlier when it is recorded
/// as furnished earlier. A note whose invoice date cannot be told (no invoice found through its reference,
/// no reference date) is refused: an invoice of any earlier year could be behind it.
fn check_note_time_limit(scope: &Scope<'_>, v: &Voucher) -> Result<Outcome<()>, GstError> {
    let Some(invoice) = crate::gstr1::note_original_date(scope.books, v) else {
        return credit_note_refused(
            v,
            "names no original invoice and no date of one, and CGST Act s.34(2) lets a note reduce tax only up to the thirtieth day of November after the financial year of that invoice; enter the invoice number as the note's reference, or the invoice's date as its reference date",
        );
    };
    if fy_start_year(invoice) >= fy_start_year(v.date) {
        return Ok(Outcome::Value(()));
    }
    match credit_note_timing(invoice, v.date, scope.facts) {
        Outcome::Value(CreditTiming::InTime) => Ok(Outcome::Value(())),
        Outcome::Value(CreditTiming::Late) => {
            let annual_return = scope.facts.annual_return_for(invoice);
            let limit = supported!(credit_note_time_limit(invoice, v.date, annual_return));
            credit_note_refused(
                v,
                &format!(
                    "corrects an invoice dated {invoice} of an earlier financial year, and CGST Act s.34(2) lets a note reduce tax only when it is declared by {limit}{}; the return that declares this note is furnished after that day, so the note does not reduce the tax",
                    if annual_return == Some(limit) {
                        ", the day the annual return was furnished"
                    } else {
                        ""
                    }
                ),
            )
        }
        Outcome::Unsupported(u) => credit_note_refused(
            v,
            &format!(
                "corrects an invoice of an earlier financial year: {}",
                u.reason
            ),
        ),
    }
}

/// A credit note takes its tax off the return. Round s83 reads it as GSTR-3B help FAQ 6 does
/// (<https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm>, read 2026-12-20): table 3.1(a) is
/// filled from GSTR-1 tables 4A to 11 and the notes of 9A to 9C, table 3.1(b) from 6A, 6B and the
/// notes on them, table 3.2 from 5A, `7B_1` and 9A to 9C. A note on a taxable or deemed export
/// supply reduces 3.1(a) (and 3.2 when the supply belongs there); one on an SEZ or an export
/// supply reduces 3.1(b). It counts only when GSTR-1 places it (see [`check_notes_placed`]). Each
/// head is rounded once per voucher as for an invoice. A note that GSTR-1 cannot place, or that
/// is past its time limit (see [`check_note_time_limit`]), is `Unsupported`.
fn add_credit_note(
    scope: &Scope<'_>,
    v: &Voucher,
    totals: &mut Totals,
) -> Result<Outcome<()>, GstError> {
    let tos = supported!(time_of_supply(v));
    if !scope.period.contains(tos) {
        return Ok(Outcome::Value(()));
    }
    if v.reverse_charge {
        return credit_note_refused(v, "is marked reverse charge, which is not worked out");
    }
    if let Some(reason) = crate::registration_type::note_across_change(scope.books, v) {
        return credit_note_refused(v, &format!("is left out: {reason}"));
    }
    let priced = supported!(price(scope, v)?);
    let scan = supported!(scan_note(scope, v, &priced)?);
    if scan.ordinary || scan.zero_nature.is_some() {
        // CGST Act s.34(2) limits a reduction of tax; a note with no taxed line reduces none.
        supported!(check_note_time_limit(scope, v)?);
    }
    let untaxed = !scan.nil_exempt.is_zero() || !scan.non_gst.is_zero();
    match supply_of(scope.books, v, true) {
        Err(reason) => return credit_note_refused(v, &reason),
        Ok(Some(s)) if s.section == EcommerceSection::Pays95 => {
            if untaxed {
                return credit_note_refused(
                    v,
                    "is on a sale on which the e-commerce operator pays the tax, and has an exempt, nil-rated or non-GST line, which no source places",
                );
            }
            return add_operator_note(v, &scan, &mut totals.operator_pays);
        }
        Ok(Some(_) | None) => {}
    }
    totals.counted_notes.push(v.id);
    if let Some(nature) = scan.zero_nature {
        if let Some(reason) = zero_rated_note_gap(scope.books, v, scope.pack, nature)? {
            return unsupported(
                "GSTR-3B table 3.1(b)",
                format!("{}: {reason}; it is not counted", label(v)),
            );
        }
        totals.zero_note_value = totals.zero_note_value.checked_add(scan.zero_value)?;
        totals.zero_note_tax = add_amounts(totals.zero_note_tax, scan.zero_heads.rounded()?)?;
        totals.zero_note_vouchers.push(v.id);
        return Ok(Outcome::Value(()));
    }
    if untaxed {
        totals.nil_exempt_notes = totals.nil_exempt_notes.checked_add(scan.nil_exempt)?;
        totals.non_gst_notes = totals.non_gst_notes.checked_add(scan.non_gst)?;
        totals.other_outward_vouchers.push(v.id);
    }
    if !scan.ordinary {
        return Ok(Outcome::Value(()));
    }
    let rounded = scan.ordinary_heads.rounded()?;
    totals.note_value = totals.note_value.checked_add(scan.ordinary_value)?;
    totals.note_tax = add_amounts(totals.note_tax, rounded)?;
    totals.note_vouchers.push(v.id);
    if matches!(priced.breakup.heads, TaxHeads::Igst) {
        add_inter_state_note(scope, v, scan.ordinary_value, rounded.integrated, totals)?;
    }
    Ok(Outcome::Value(()))
}

fn customer_debit_refused<T>(v: &Voucher, why: &str) -> Result<Outcome<T>, GstError> {
    unsupported(
        "a debit note on a customer's invoice in GSTR-3B",
        format!(
            "{} {why}; it is not counted, so no figure is shown",
            label(v)
        ),
    )
}

/// A debit note raised on a customer's invoice adds its tax to table 3.1(a) of the month it is
/// issued, and to table 3.2 where an invoice of its kind goes (round s105). GSTR-3B table 3.1(a)
/// is filled from GSTR-1 table 9B, which "carries credit and debit notes" on the invoices of
/// tables 4, 5, 6C and 15 (GSTR-3B help,
/// <https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm>, read 2026-12-20); CGST Act
/// s.34(4) has the note declared in the return of the month it is issued. It counts only where
/// GSTR-1 places it (see [`check_notes_placed`]), so the two returns agree. Since round s111 one
/// on a deemed export (table 6C) adds to 3.1(a) and one on an export or a supply to an SEZ (tables
/// 6A and 6B) to 3.1(b): the help's rows for the two tables name "9B Credit/Debit Notes pertaining
/// to invoices declared in" 6C and in 6A, 6B (read again 2026-12-25). A note with a line
/// that is not taxable or with lines of two kinds, on a sale through an operator, under reverse charge, or whose supply
/// date is not its date is `Unsupported`, naming the voucher.
fn add_customer_debit_note(
    scope: &Scope<'_>,
    v: &Voucher,
    totals: &mut Totals,
) -> Result<Outcome<()>, GstError> {
    if !scope.period.contains(v.date) {
        return Ok(Outcome::Value(()));
    }
    if v.reverse_charge {
        return customer_debit_refused(v, "is marked reverse charge, which is not worked out");
    }
    if let Some(reason) = crate::registration_type::note_across_change(scope.books, v) {
        return customer_debit_refused(v, &format!("is left out: {reason}"));
    }
    if v.rare.supply_date.is_some_and(|d| d != v.date) {
        return customer_debit_refused(
            v,
            "has a supply date that is not its date, and the month of the note decides",
        );
    }
    match supply_of(scope.books, v, true) {
        Err(reason) => return customer_debit_refused(v, &reason),
        Ok(Some(_)) => {
            return customer_debit_refused(
                v,
                "is on a sale through an e-commerce operator, which is not worked out",
            );
        }
        Ok(None) => {}
    }
    let priced = supported!(price(scope, v)?);
    let masters = &scope.books.masters;
    let mut taxable = Paise::ZERO;
    let mut heads = HeadSums::default();
    let mut found: Option<SupplyKind> = None;
    for (position, line_tax) in priced.positions.iter().zip(&priced.breakup.lines) {
        let kind = supported!(classify_line(v, *position, masters, &priced.rules)?);
        // GSTR-1 Table 8 is read as net of credit notes only: no source places a debit note there.
        if matches!(
            note_line(kind),
            NoteLine::NilExempt | NoteLine::NonGst | NoteLine::Unplaced
        ) {
            return customer_debit_refused(
                v,
                "has an exempt, nil-rated, non-GST or advance line, and no source read places such a debit note",
            );
        }
        if found.is_some_and(|k| k != kind) {
            return customer_debit_refused(
                v,
                "has lines of two kinds of supply; enter one debit note for each",
            );
        }
        found = Some(kind);
        // Exempt goods exported or sent to an SEZ are zero-rated (as in [`scan_note`]).
        let fits = match note_line(kind) {
            NoteLine::ZeroRated(_) => line_tax.taxability != Taxability::NonGst,
            NoteLine::Ordinary | NoteLine::NilExempt | NoteLine::NonGst | NoteLine::Unplaced => {
                line_tax.taxability == Taxability::Taxable
            }
        };
        if !fits {
            return Err(disagree(v));
        }
        taxable = taxable.checked_add(line_tax.taxable)?;
        heads.add_line(line_tax)?;
    }
    if taxable.is_zero() {
        return customer_debit_refused(v, "has no taxed line");
    }
    totals.counted_notes.push(v.id);
    match found.map(note_line) {
        Some(NoteLine::ZeroRated(_)) => add_zero_rated(totals, v.id, taxable, &heads)?,
        Some(NoteLine::Ordinary | NoteLine::NilExempt | NoteLine::NonGst | NoteLine::Unplaced)
        | None => {
            add_taxable(scope, v, (taxable, &heads), &priced, totals)?;
        }
    }
    Ok(Outcome::Value(()))
}

/// A credit note on a sale on which the operator pays the tax: it reduces table 3.1.1(ii), never
/// 3.1(a) or 3.2.
fn add_operator_note(
    v: &Voucher,
    scan: &NoteScan,
    pays: &mut OperatorPays,
) -> Result<Outcome<()>, GstError> {
    if scan.zero_nature.is_some() {
        return credit_note_refused(
            v,
            "is on a sale through an e-commerce operator that pays the tax, and has SEZ or export lines, which no source places",
        );
    }
    pays.note_value = pays.note_value.checked_add(scan.ordinary_value)?;
    pays.note_tax = add_amounts(pays.note_tax, scan.ordinary_heads.rounded()?)?;
    pays.vouchers.push(v.id);
    pays.counted.push(v.id);
    Ok(Outcome::Value(()))
}

/// Checks that GSTR-1 of the period places every credit note counted: a note it leaves out is not
/// in GSTR-3B either, and the working says which, so the two returns agree.
fn check_notes_placed(
    scope: &Scope<'_>,
    gstin: &Gstin,
    totals: &Totals,
) -> Result<Outcome<()>, GstError> {
    if totals.counted_notes.is_empty() {
        return Ok(Outcome::Value(()));
    }
    let found = first_unplaced_note(
        scope.books,
        gstin,
        scope.period,
        scope.pack,
        &totals.counted_notes,
    )?;
    match supported!(found) {
        Some((id, reason)) => {
            let name = scope
                .books
                .vouchers
                .get(&id)
                .map_or_else(|| "a voucher no longer in the books".to_owned(), label);
            unsupported(
                "GSTR-3B net of credit notes",
                format!(
                    "{name}: GSTR-1 does not place it ({reason}); it is not counted, so no figure is shown"
                ),
            )
        }
        None => Ok(Outcome::Value(())),
    }
}

/// First return period in which table 3.1 takes a figure below zero. The portal's manual, "Create
/// and Submit GSTR-3B" (<https://tutorial.gst.gov.in/userguide/returns/Create_and_Submit_GSTR3B.htm>,
/// read 2026-12-25): "Due to the allowing negative values in Table 3.1 and Table 3.1.1 of Form
/// GSTR-3B from September, 2024 ... the Net Tax Payable including negative liability if any, will be
/// displayed". The figure is the form's own: "Value of Taxable Supplies = Value of invoices +
/// value of Debit Notes - value of credit notes + ..." (FORM GSTR-3B instruction 1, CGST Rules Part
/// B, <https://cbic-gst.gov.in/pdf/CGST-Rules-2017-Part-B-Forms.pdf>, read 2026-12-25). The portal
/// still fills such a figure as zero (GSTR-3B help FAQ 6), so the user has to enter it. Before,
/// what became of the rest was not read. The payment of tax is not worked out from such a figure:
/// the liability below zero goes to the Negative Liability Statement, which the books do not hold.
pub const NEGATIVE_3_1_FROM: Date = time::macros::date!(2024 - 09 - 01);

/// Takes the ordinary credit notes off table 3.1(a) and, where their supply is in it, table 3.2.
/// A net below zero is given as it is from September 2024 (see [`NEGATIVE_3_1_FROM`]) and is
/// `Unsupported` before.
fn net_ordinary_notes(period: Period, totals: &mut Totals) -> Result<Outcome<()>, GstError> {
    if totals.note_vouchers.is_empty() {
        return Ok(Outcome::Value(()));
    }
    let value = totals
        .outward_taxable_value
        .checked_sub(totals.note_value)?;
    let tax = sub_amounts(totals.outward_tax, totals.note_tax)?;
    let below_zero = [value, tax.integrated, tax.central, tax.state_ut, tax.cess]
        .iter()
        .any(|p| p.is_negative());
    if below_zero && period.from() < NEGATIVE_3_1_FROM {
        return unsupported(
            "GSTR-3B table 3.1(a) net of credit notes",
            "the credit notes of this period are more than the supplies reported in it, so a figure of 3.1(a) would be below zero; the portal fills such a figure as zero, and what it carries forward depends on figures the books do not hold; enter it in the portal by hand",
        );
    }
    totals.outward_taxable_value = value;
    totals.outward_tax = tax;
    totals.outward_vouchers.append(&mut totals.note_vouchers);
    totals.outward_vouchers.sort_unstable();
    net_inter_state_notes(totals)?;
    Ok(Outcome::Value(()))
}

/// Takes the notes off the rows of table 3.2; a row below zero makes the table `Unsupported`.
fn net_inter_state_notes(totals: &mut Totals) -> Result<(), GstError> {
    let notes = std::mem::take(&mut totals.inter_state_notes);
    for (key, (note_value, note_igst)) in notes {
        let entry = totals
            .inter_state
            .entry(key)
            .or_insert((Paise::ZERO, Paise::ZERO));
        entry.0 = entry.0.checked_sub(note_value)?;
        entry.1 = entry.1.checked_sub(note_igst)?;
        let (value, igst) = *entry;
        if value.is_negative() || igst.is_negative() {
            rc_unsupported(
                &mut totals.inter_state_unsupported,
                Unsupported {
                    what: "GSTR-3B table 3.2 net of credit notes".to_owned(),
                    reason: format!(
                        "the credit notes of this period on supplies to {} in {} are more than the supplies in table 3.2; the portal fills such a figure as zero, and what it carries forward depends on figures the books do not hold; enter it in the portal by hand",
                        recipient_words(key.0),
                        key.1.name()
                    ),
                },
            );
        } else if value.is_zero() && igst.is_zero() {
            totals.inter_state.remove(&key);
        }
    }
    Ok(())
}

/// Takes the exempt, nil-rated and non-GST lines of credit notes off 3.1(c) and 3.1(e) (module
/// `gstr1::nil_notes`, with the sources). A net below zero is given as it is from September 2024
/// (see [`NEGATIVE_3_1_FROM`], which is of the whole of table 3.1) and is `Unsupported` before.
fn net_untaxed_notes(period: Period, totals: &mut Totals) -> Result<Outcome<()>, GstError> {
    let nil_exempt = totals
        .outward_nil_exempt_value
        .checked_sub(totals.nil_exempt_notes)?;
    let non_gst = totals
        .outward_non_gst_value
        .checked_sub(totals.non_gst_notes)?;
    let below_zero = nil_exempt.is_negative() || non_gst.is_negative();
    if below_zero && period.from() < NEGATIVE_3_1_FROM {
        return unsupported(
            "GSTR-3B tables 3.1(c) and 3.1(e) net of credit notes",
            "the credit notes on exempt, nil-rated or non-GST supplies of this period are more than those supplies, so the figure would be below zero; enter it in the portal by hand",
        );
    }
    totals.outward_nil_exempt_value = nil_exempt;
    totals.outward_non_gst_value = non_gst;
    totals.other_outward_vouchers.sort_unstable();
    Ok(Outcome::Value(()))
}

/// Takes the credit notes off table 3.1(b). A net below zero is given as it is from September
/// 2024 (see [`NEGATIVE_3_1_FROM`]) and is `Unsupported` before.
fn net_zero_rated_notes(period: Period, totals: &mut Totals) -> Result<Outcome<()>, GstError> {
    if totals.zero_note_vouchers.is_empty() {
        return Ok(Outcome::Value(()));
    }
    let value = totals
        .zero_rated_value
        .checked_sub(totals.zero_note_value)?;
    let tax = sub_amounts(totals.zero_rated_tax, totals.zero_note_tax)?;
    let below_zero = [value, tax.integrated, tax.central, tax.state_ut, tax.cess]
        .iter()
        .any(|p| p.is_negative());
    if below_zero && period.from() < NEGATIVE_3_1_FROM {
        return unsupported(
            "GSTR-3B table 3.1(b) net of credit notes",
            "the credit notes on SEZ and export supplies of this period are more than the supplies reported in it, so a figure of 3.1(b) would be below zero; the portal fills such a figure as zero, and what it carries forward depends on figures the books do not hold; enter it in the portal by hand",
        );
    }
    totals.zero_rated_value = value;
    totals.zero_rated_tax = tax;
    totals
        .zero_rated_vouchers
        .append(&mut totals.zero_note_vouchers);
    totals.zero_rated_vouchers.sort_unstable();
    Ok(Outcome::Value(()))
}

/// A debit note GSTR-3B does not count: the whole working is `Unsupported`, naming the note and
/// what to change.
fn debit_note_refused<T>(v: &Voucher, why: &str) -> Result<Outcome<T>, GstError> {
    unsupported(
        "DebitNote in a GSTR-3B period",
        format!(
            "{} {why}; it is not counted, so no figure is shown",
            label(v)
        ),
    )
}

/// The calendar month holding `day`.
fn month_containing(day: Date) -> Result<Period, GstError> {
    let last_day = time::util::days_in_month(day.month(), day.year());
    let first = day
        .replace_day(1)
        .map_err(|e| invalid("date", e.to_string()))?;
    let last = day
        .replace_day(last_day)
        .map_err(|e| invalid("date", e.to_string()))?;
    Ok(Period::new(first, last)?)
}

/// The purchase a debit note corrects: a purchase of the same supplier whose supplier's bill
/// number (the purchase's reference) is the note's reference, as the note screen finds it. The
/// note's reference date, when given, must be the bill's date. `Err` is the reason it cannot be
/// found.
fn original_purchase<'a>(books: &'a Books, note: &Voucher) -> Result<&'a Voucher, String> {
    if note.party.is_none() {
        return Err("names no supplier (its party is empty); set the supplier".to_owned());
    }
    let Some(wanted) = note
        .reference
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
    else {
        return Err("names no purchase (its reference is empty); enter the supplier's invoice number it corrects as the note's reference, because the credit to take off depends on that purchase".to_owned());
    };
    let found: Vec<&'a Voucher> = books
        .vouchers
        .values()
        .filter(|o| {
            books
                .masters
                .voucher_types
                .get(&o.type_id)
                .is_some_and(|t| t.base == BaseVoucherKind::Purchase)
                && o.party == note.party
                && (o.status == VoucherStatus::Regular || o.status == VoucherStatus::PostDated)
                && o.reference
                    .as_deref()
                    .is_some_and(|n| n.trim().eq_ignore_ascii_case(wanted))
                && note
                    .reference_date
                    .is_none_or(|d| o.reference_date == Some(d))
        })
        .collect();
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(format!(
            "has the reference `{wanted}`, which is no purchase of this supplier with that supplier's invoice number (and date, when the note gives one); enter the number of the supplier's invoice it corrects"
        )),
        [_, _, ..] => Err(format!(
            "has the reference `{wanted}`, which names {} purchases of this supplier; give the invoice's date as the note's reference date",
            found.len()
        )),
    }
}

/// The credit eligibility of the purchase line a debit note's line corrects: the purchase's own
/// lines on the same ledger. `Unsupported` when the purchase has none, or its lines there differ.
fn eligibility_from_purchase(
    scope: &Scope<'_>,
    note: &Voucher,
    original: &Voucher,
    position: usize,
) -> Result<Outcome<ItcEligibility>, GstError> {
    let ledger = match note.mode {
        VoucherMode::AccountingInvoice => note.ledger_lines.get(position).map(|l| l.ledger),
        VoucherMode::ItemInvoice => note.inventory_lines.get(position).and_then(|l| l.ledger),
        VoucherMode::AsVoucher => None,
    };
    let Some(ledger) = ledger else {
        return debit_note_refused(
            note,
            "has a line with no purchase ledger, so the purchase line it corrects cannot be found; enter it as an invoice with a ledger on every line",
        );
    };
    let _ = supported!(time_of_supply(original));
    let on = scope.books.masters.rate_day(original);
    let rules = supported!(scope.pack.for_time_of_supply(on));
    let mut found: Option<ItcEligibility> = None;
    for (index, line) in original.ledger_lines.iter().enumerate() {
        if line.ledger != ledger {
            continue;
        }
        let this = supported!(itc_eligibility(
            original,
            index,
            &scope.books.company,
            &scope.books.masters,
            &rules,
        )?);
        if let Some(earlier) = &found {
            if *earlier != this {
                return debit_note_refused(
                    note,
                    "corrects a purchase whose lines on one ledger differ in whether their credit is claimable, so which one is returned cannot be told; split the purchase's lines or the note's",
                );
            }
        } else {
            found = Some(this);
        }
    }
    match found {
        Some(eligibility) => Ok(Outcome::Value(eligibility)),
        None => debit_note_refused(
            note,
            "has a line on a ledger that the purchase it corrects has no line on, so the credit it returns cannot be found; enter the note on the purchase's own ledger",
        ),
    }
}

/// A debit note on a purchase received in another State than its place of supply is refused: its
/// credit is in table 4(D)(2), and how a note nets against that row is not worked out.
fn original_state_check(
    scope: &Scope<'_>,
    note: &Voucher,
    original: &Voucher,
) -> Result<Outcome<()>, GstError> {
    let masters = &scope.books.masters;
    let heads = supported!(purchase_heads(original, masters, &scope.books.company)?);
    if received_in_other_state(scope, original, heads) {
        return debit_note_refused(
            note,
            "corrects a purchase received in another State than its place of supply, whose credit is in table 4(D)(2); how a note nets against it is not worked out, so adjust 4(D)(2) for this note in the portal by hand",
        );
    }
    Ok(Outcome::Value(()))
}

/// A debit note to a supplier (a purchase return or price cut, the supplier's credit note) takes
/// its tax off table 4(A)(5) of the return of the month it is dated in (round s84). The portal's
/// GSTR-3B help fills 4A(5) "on net basis" from GSTR-2B, with the supplier's credit notes taken
/// off, and says "Above sections covers Invoices, Debit notes and Credit notes on net basis"
/// (tutorial.gst.gov.in/userguide/returns/GSTR3B.htm, read 2026-12-20). The tax comes from the
/// note; whether it was eligible comes from the purchase it corrects, found by the note's
/// reference: eligible credit leaves 4(A)(5) and the claimable credit, blocked or marked credit
/// leaves 4(A)(5) and 4(B)(1) alike (the credit was never claimable, so it is not reversed
/// twice). Not worked out, so the working is `Unsupported`, naming the note: a reverse-charge
/// note or purchase, a supplier that is composition or unregistered, a line that is exempt, nil
/// rated or non-GST (table 5), a purchase that cannot be found, or one dated after the note.
fn add_debit_note(
    scope: &Scope<'_>,
    v: &Voucher,
    totals: &mut Totals,
) -> Result<Outcome<()>, GstError> {
    if !scope.period.contains(v.date) {
        return Ok(Outcome::Value(()));
    }
    let masters = &scope.books.masters;
    if v.reverse_charge {
        return debit_note_refused(
            v,
            "is marked reverse charge; how a debit note nets against table 3.1(d) and 4(A)(3) is not worked out",
        );
    }
    if no_tax_supplier(v, masters)?.is_some() {
        return debit_note_refused(
            v,
            "is to a composition or unregistered supplier, whose purchases carry no input tax; their return in table 5 is not worked out, as no official page says that table 5 is net of debit notes; adjust table 5 for this note in the portal by hand",
        );
    }
    let original = match original_purchase(scope.books, v) {
        Ok(found) => found,
        Err(why) => return debit_note_refused(v, &why),
    };
    if original.date > v.date {
        return debit_note_refused(v, "is dated before the purchase it corrects");
    }
    let origin_scope = Scope {
        books: scope.books,
        period: month_containing(original.date)?,
        pack: scope.pack,
        facts: scope.facts,
    };
    if supported!(route(&origin_scope, original)?) == Route::Reverse {
        return debit_note_refused(
            v,
            "corrects a purchase under reverse charge (or from an unregistered supplier); how the note nets against it is not worked out, so enter the return in the portal's table 3.1(d) and 4(A)(3) by hand",
        );
    }
    if no_tax_supplier(original, masters)?.is_some() {
        return debit_note_refused(
            v,
            "corrects a purchase from a composition or unregistered supplier, which carries no input tax",
        );
    }
    supported!(original_state_check(scope, v, original)?);
    if supported!(credit_is_late(scope, original, original.date)) {
        return debit_note_refused(
            v,
            "corrects a purchase whose credit was past its time limit (CGST Act s.16(4)); that credit is in table 4(D)(2), and how a note nets against it is not worked out, so adjust 4(D)(2) for this note in the portal by hand",
        );
    }
    let priced = supported!(price(scope, v)?);
    let mut split = CreditSplit::default();
    for (position, line_tax) in priced.positions.iter().zip(&priced.breakup.lines) {
        if line_tax.taxability != Taxability::Taxable {
            return debit_note_refused(
                v,
                "has an exempt, nil-rated or non-GST line; its return in table 5 is not worked out, as no official page says that table 5 is net of debit notes; adjust table 5 for this note in the portal by hand",
            );
        }
        let eligibility = supported!(eligibility_from_purchase(scope, v, original, *position)?);
        split.add(&eligibility, line_tax)?;
    }
    let credit = split.rounded(v)?;
    if credit.other_ineligible != Gstr3bTaxAmounts::default() {
        return debit_note_refused(
            v,
            "corrects a purchase whose credit was marked as past the time limit or as received in another State; that credit is in table 4(D)(2), and how a note nets against it is not worked out, so adjust 4(D)(2) for this note in the portal by hand",
        );
    }
    let sums = &mut totals.debit;
    sums.eligible = add_amounts(sums.eligible, credit.eligible)?;
    sums.in_4a = add_amounts(sums.in_4a, credit.in_4a)?;
    sums.reversed = add_amounts(sums.reversed, credit.reversed)?;
    sums.not_claimable = add_amounts(sums.not_claimable, credit.not_claimable)?;
    sums.counted = sums.counted.saturating_add(1);
    if credit.eligible != Gstr3bTaxAmounts::default() {
        sums.vouchers.push(v.id);
    }
    if let Some(u) = credit.table_4_issue {
        rc_unsupported(&mut totals.table_4_unsupported, u);
    }
    Ok(Outcome::Value(()))
}

/// `true` when any head of `amounts` is below zero.
pub(crate) fn has_negative(amounts: Gstr3bTaxAmounts) -> bool {
    [
        amounts.integrated,
        amounts.central,
        amounts.state_ut,
        amounts.cess,
    ]
    .iter()
    .any(|p| p.is_negative())
}

/// Takes the debit notes off the credit of the purchases of the period. The help lets 4(A)(5)
/// carry a negative figure, but how 4(C) and the set-off treat it was not read, so a head that the
/// notes take below zero (a purchase returned in a later month than its credit was taken) is
/// `Unsupported`, as for the credit notes.
fn net_debit_notes(totals: &mut Totals) -> Result<Outcome<()>, GstError> {
    if totals.debit.counted == 0 {
        return Ok(Outcome::Value(()));
    }
    let eligible = sub_amounts(totals.itc_all_other, totals.debit.eligible)?;
    let in_4a = sub_amounts(totals.itc_available_all_other, totals.debit.in_4a)?;
    let reversed = sub_amounts(totals.itc_permanent_reversal, totals.debit.reversed)?;
    let not_claimable = sub_amounts(totals.itc_not_claimable, totals.debit.not_claimable)?;
    if [eligible, in_4a, reversed, not_claimable]
        .into_iter()
        .any(has_negative)
    {
        return unsupported(
            "GSTR-3B table 4(A)(5) net of debit notes",
            "the debit notes of this period take more credit off than the purchases of the period carry, so a head of 4(A)(5) would be below zero; the portal can show a negative 4(A)(5), but no official page says how 4(C) is worked from one, so no figure is shown; enter 4(A)(5) of this month in the portal by hand",
        );
    }
    totals.itc_all_other = eligible;
    totals.itc_available_all_other = in_4a;
    totals.itc_permanent_reversal = reversed;
    totals.itc_not_claimable = not_claimable;
    totals.itc_vouchers.append(&mut totals.debit.vouchers);
    totals.itc_vouchers.sort_unstable();
    Ok(Outcome::Value(()))
}

/// Adds a voucher's zero-rated lines to table 3.1(b), when it has any.
fn add_zero_rated(
    totals: &mut Totals,
    id: VoucherId,
    value: Paise,
    heads: &HeadSums,
) -> Result<(), GstError> {
    if !value.is_zero() {
        totals.zero_rated_value = totals.zero_rated_value.checked_add(value)?;
        totals.zero_rated_tax = add_amounts(totals.zero_rated_tax, heads.rounded()?)?;
        totals.zero_rated_vouchers.push(id);
    }
    Ok(())
}

/// A table 3.2 recipient kind as a message says it.
const fn recipient_words(kind: InterStateRecipient) -> &'static str {
    match kind {
        InterStateRecipient::Unregistered => "unregistered persons",
        InterStateRecipient::Composition => "composition taxpayers",
        InterStateRecipient::Uin => "UIN holders",
    }
}

/// The table 3.2 row (recipient kind and place of supply) an inter-State sale or credit note
/// belongs to, or `None` when it is not in table 3.2 (CBIC Circular 170/02/2022-GST para 3.2 and
/// 3.3): a sale to a registered person is not, and one whose party or place cannot be read makes
/// table 3.2 `Unsupported`. A voucher with no party is an unregistered buyer's, as in GSTR-1.
fn inter_state_key(
    scope: &Scope<'_>,
    v: &Voucher,
    totals: &mut Totals,
) -> Result<Option<(InterStateRecipient, StateCode)>, GstError> {
    let recipient = match v.party {
        None => InterStateRecipient::Unregistered,
        Some(party_id) => {
            let party = scope
                .books
                .masters
                .ledgers
                .get(&party_id)
                .ok_or_else(|| not_found(format!("party ledger {}", party_id.0)))?;
            // A cash sale whose source names a registered buyer: the tax of 3.1(a) is the same
            // whoever the buyer is, but 3.2 takes supplies to unregistered persons.
            let masters = &scope.books.masters;
            let base = masters.voucher_types.get(&v.type_id).map(|t| t.base);
            if let Some(note) = base.and_then(|b| registered_buyer_note(masters, b, v)) {
                rc_unsupported(
                    &mut totals.inter_state_unsupported,
                    Unsupported {
                        what: "GSTR-3B table 3.2".to_owned(),
                        reason: format!("{}: {note}", label(v)),
                    },
                );
                return Ok(None);
            }
            // As GSTR-1 does, whose rows the portal fills table 3.2 from.
            let registration = party.party_on(v.date).map(|d| d.registration);
            // Cash or a bank as the party is a cash sale, as with no party (round s110).
            let cash_sale = is_money_ledger(&scope.books.masters, party);
            let Some(registration) =
                registration.or(cash_sale.then_some(RegistrationType::Unregistered))
            else {
                rc_unsupported(
                    &mut totals.inter_state_unsupported,
                    Unsupported {
                        what: "GSTR-3B table 3.2".to_owned(),
                        reason: format!(
                            "{}: the party ledger `{}` has no registration details, so whether the sale belongs in 3.2 is not known",
                            label(v),
                            party.name
                        ),
                    },
                );
                return Ok(None);
            };
            match registration {
                RegistrationType::Unregistered | RegistrationType::Consumer => {
                    InterStateRecipient::Unregistered
                }
                RegistrationType::Composition => InterStateRecipient::Composition,
                RegistrationType::Uin => InterStateRecipient::Uin,
                RegistrationType::Regular | RegistrationType::Sez | RegistrationType::Overseas => {
                    return Ok(None);
                }
            }
        }
    };
    let Some(place) = v.place_of_supply else {
        rc_unsupported(
            &mut totals.inter_state_unsupported,
            Unsupported {
                what: "GSTR-3B table 3.2".to_owned(),
                reason: format!("{} has no place of supply", label(v)),
            },
        );
        return Ok(None);
    };
    Ok(Some((recipient, place)))
}

/// Adds an inter-State sale's 3.1(a) value and IGST to table 3.2 when its recipient is
/// unregistered, a composition taxpayer or a UIN holder.
fn add_inter_state(
    scope: &Scope<'_>,
    v: &Voucher,
    taxable: Paise,
    igst: Paise,
    totals: &mut Totals,
) -> Result<(), GstError> {
    let Some(key) = inter_state_key(scope, v, totals)? else {
        return Ok(());
    };
    let entry = totals
        .inter_state
        .entry(key)
        .or_insert((Paise::ZERO, Paise::ZERO));
    entry.0 = entry.0.checked_add(taxable)?;
    entry.1 = entry.1.checked_add(igst)?;
    Ok(())
}

/// As [`add_inter_state`], for an inter-State credit note: the row it reduces, taken off when the
/// notes are netted.
fn add_inter_state_note(
    scope: &Scope<'_>,
    v: &Voucher,
    taxable: Paise,
    igst: Paise,
    totals: &mut Totals,
) -> Result<(), GstError> {
    let Some(key) = inter_state_key(scope, v, totals)? else {
        return Ok(());
    };
    let entry = totals
        .inter_state_notes
        .entry(key)
        .or_insert((Paise::ZERO, Paise::ZERO));
    entry.0 = entry.0.checked_add(taxable)?;
    entry.1 = entry.1.checked_add(igst)?;
    Ok(())
}

/// Adds a purchase line's value to the inter-State or intra-State column of a table 5 row.
fn add_inter_intra(row: &mut InterIntra, heads: TaxHeads, value: Paise) -> Result<(), GstError> {
    match heads {
        TaxHeads::Igst => row.inter_state = row.inter_state.checked_add(value)?,
        TaxHeads::CgstSgst | TaxHeads::CgstUtgst => {
            row.intra_state = row.intra_state.checked_add(value)?;
        }
    }
    Ok(())
}

/// [`purchase_line_of`] for taxed line `k` of `v`, or why it cannot be told, naming the voucher.
fn purchase_ledger_line(v: &Voucher, ledger: LedgerId, k: usize) -> Outcome<usize> {
    match purchase_line_of(v, ledger) {
        Ok(index) => Outcome::Value(index),
        Err(why) => Outcome::unsupported(
            "ITC on a purchase line whose ledger line cannot be told",
            format!("line {} of {}: {why}", k + 1, label(v)),
        ),
    }
}

/// The position in `ledger_lines` that carries the purchase line `k` for the ITC check.
fn itc_line_index(v: &Voucher, k: usize, position: usize) -> Outcome<usize> {
    match v.mode {
        VoucherMode::AccountingInvoice => Outcome::Value(position),
        VoucherMode::ItemInvoice => {
            let Some(ledger) = v.inventory_lines.get(position).and_then(|l| l.ledger) else {
                return Outcome::unsupported(
                    "ITC on an inventory line without a purchase ledger",
                    format!(
                        "line {} of {} has no ledger, so its credit cannot be decided",
                        k + 1,
                        label(v)
                    ),
                );
            };
            purchase_ledger_line(v, ledger, k)
        }
        VoucherMode::AsVoucher => Outcome::unsupported(
            "ITC on a voucher entered as plain Dr/Cr lines",
            "enter it as an invoice so that purchase lines can be identified",
        ),
    }
}

/// Where a purchase goes: the forward-charge tables or the reverse-charge ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
    Forward,
    Reverse,
}

/// Marked, from an unregistered supplier, or unmarked with no GST posted on a notified class:
/// reverse-charge tables. Everything else: forward charge.
fn route(scope: &Scope<'_>, v: &Voucher) -> Result<Outcome<Route>, GstError> {
    if v.reverse_charge {
        return Ok(Outcome::Value(Route::Reverse));
    }
    let masters = &scope.books.masters;
    if let Some(party_id) = v.party {
        let party = masters
            .ledgers
            .get(&party_id)
            .ok_or_else(|| not_found(format!("party ledger {}", party_id.0)))?;
        if let Some(details) = party.party_on(masters.supply_day(v)) {
            match details.registration {
                RegistrationType::Unregistered | RegistrationType::Consumer => {
                    // Reverse charge unless the books rule it out (round s75): then the purchase
                    // is a no-tax one and goes the forward way, to table 5 alone.
                    if unregistered_untaxed(scope, v)? {
                        return Ok(Outcome::Value(Route::Forward));
                    }
                    return Ok(Outcome::Value(Route::Reverse));
                }
                RegistrationType::Regular
                | RegistrationType::Composition
                | RegistrationType::Sez
                | RegistrationType::Overseas
                | RegistrationType::Uin => {}
            }
        }
    }
    // The class check guards the forward credit of 4(A)(5), which counts only purchases dated in
    // the period, and a supply the user dated in it; an unmarked purchase from a registered
    // supplier with neither date in the period is in no table of it.
    let in_period = scope.period.contains(v.date)
        || v.rare.supply_date.is_some_and(|d| scope.period.contains(d));
    if !in_period {
        return Ok(Outcome::Value(Route::Forward));
    }
    match v.mode {
        VoucherMode::AccountingInvoice | VoucherMode::ItemInvoice => {}
        // G4 refuses it on the forward path with its own reason.
        VoucherMode::AsVoucher => return Ok(Outcome::Value(Route::Forward)),
    }
    // A pack with no rule on the voucher date has no class list either: the forward path decides
    // (and refuses the voucher itself when it is in the period).
    let Outcome::Value(rules) = scope.pack.for_time_of_supply(v.date) else {
        return Ok(Outcome::Value(Route::Forward));
    };
    let pack_has_list = crate::rcm::pack_lists_classes(scope.pack);
    match unmarked_class_match(v, masters, &rules, pack_has_list)? {
        Outcome::Value(Some(_)) => Ok(Outcome::Value(Route::Reverse)),
        Outcome::Value(None) => Ok(Outcome::Value(Route::Forward)),
        Outcome::Unsupported(u) => unsupported(u.what, format!("{}: {}", label(v), u.reason)),
    }
}

/// `true` when an unmarked purchase from an unregistered supplier is certainly not under reverse
/// charge: it is entered as an invoice, posts no tax, and no notified class reaches its lines
/// ([`crate::rcm::untaxed_purchase_class`], on the rule set of its date). Anything that cannot be
/// told is `false`, and the purchase stays on the reverse-charge path as before.
fn unregistered_untaxed(scope: &Scope<'_>, v: &Voucher) -> Result<bool, GstError> {
    match v.mode {
        VoucherMode::AccountingInvoice | VoucherMode::ItemInvoice => {}
        VoucherMode::AsVoucher => return Ok(false),
    }
    let Outcome::Value(rules) = scope.pack.for_time_of_supply(v.date) else {
        return Ok(false);
    };
    let masters = &scope.books.masters;
    if !matches!(crate::rcm::posts_tax(v, masters)?, Outcome::Value(false)) {
        return Ok(false);
    }
    Ok(matches!(
        crate::rcm::untaxed_purchase_class(v, masters, &rules, true)?,
        Outcome::Value(None)
    ))
}

/// Row 2 of CMP-08 for a composition company: `Value` when no purchase whose time of supply can
/// fall in `period` attracts reverse charge, so the row is nil, by the same routing as 3.1(d).
///
/// A purchase routed to reverse charge is checked with [`reverse_charge`], which answers only
/// `NotApplicable` without the recipient: the pack's recipient conditions are not checked for a
/// composition taxpayer (`packs/rcm.toml`), so any purchase that may be payable makes the row
/// `Unsupported`. So do a purchase from a party outside India ("import of services") and a debit
/// note touching the period (the table is net of debit notes).
pub(crate) fn composition_reverse_charge_nil(
    books: &Books,
    period: Period,
    pack: &RulePack,
) -> Result<Outcome<()>, GstError> {
    // Row 2 reads no credit, so nothing recorded about the returns bears on it.
    let facts = ReturnFacts::default();
    let scope = Scope {
        books,
        period,
        pack,
        facts: &facts,
    };
    for v in books.vouchers.values() {
        supported!(composition_rc_voucher(&scope, v)?);
    }
    Ok(Outcome::Value(()))
}

/// One voucher of [`composition_reverse_charge_nil`]: `Value` when it adds nothing to row 2.
fn composition_rc_voucher(scope: &Scope<'_>, v: &Voucher) -> Result<Outcome<()>, GstError> {
    let period = scope.period;
    let masters = &scope.books.masters;
    match v.status {
        VoucherStatus::Optional | VoucherStatus::Cancelled => return Ok(Outcome::Value(())),
        VoucherStatus::Regular | VoucherStatus::PostDated => {}
    }
    let voucher_type = masters
        .voucher_types
        .get(&v.type_id)
        .ok_or_else(|| not_found(format!("voucher type {}", v.type_id.0)))?;
    match voucher_type.base {
        BaseVoucherKind::Purchase => {}
        // A debit note raised on a customer is an outward document (round s105).
        BaseVoucherKind::DebitNote if v.rare.customer_debit_note => {
            return Ok(Outcome::Value(()));
        }
        BaseVoucherKind::DebitNote => {
            if touches_period(v, period) {
                return unsupported(
                    "reverse charge net of debit notes",
                    format!(
                        "{} is a debit note; whether it adjusts a reverse-charge purchase is not worked out",
                        label(v)
                    ),
                );
            }
            return Ok(Outcome::Value(()));
        }
        BaseVoucherKind::Sales
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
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
        | BaseVoucherKind::PurchaseOrder => return Ok(Outcome::Value(())),
    }
    let may_be_rc = v.reverse_charge
        || touches_period(v, period)
        || (v.rare.supply_date.is_none()
            && v.date >= lookback_start(period)
            && v.date <= period.to());
    if !may_be_rc {
        return Ok(Outcome::Value(()));
    }
    if let Some(party_id) = v.party {
        let party = masters
            .ledgers
            .get(&party_id)
            .ok_or_else(|| not_found(format!("party ledger {}", party_id.0)))?;
        if party
            .party_on(masters.supply_day(v))
            .is_some_and(|d| d.registration == RegistrationType::Overseas)
        {
            return unsupported(
                "import of services under reverse charge",
                format!(
                    "{} is from a party outside India; import of services is not worked out",
                    label(v)
                ),
            );
        }
    }
    match supported!(route(scope, v)?) {
        Route::Forward => composition_forward_checked(scope, v),
        Route::Reverse => composition_rc_payable(scope, v),
    }
}

/// A purchase [`route`] sends forward. For 3B the forward path refuses what the class check
/// could not look at; row 2 has no forward path, so it refuses here: a purchase dated in the
/// period entered as plain lines, or with no rule set or no class list on its date.
fn composition_forward_checked(scope: &Scope<'_>, v: &Voucher) -> Result<Outcome<()>, GstError> {
    let period = scope.period;
    let in_period =
        period.contains(v.date) || v.rare.supply_date.is_some_and(|d| period.contains(d));
    if !in_period {
        return Ok(Outcome::Value(()));
    }
    let refuse = |reason: &str| {
        unsupported(
            "reverse charge for a composition taxpayer",
            format!("{}: {reason}", label(v)),
        )
    };
    match v.mode {
        VoucherMode::AccountingInvoice | VoucherMode::ItemInvoice => {}
        VoucherMode::AsVoucher => {
            return refuse(
                "entered as plain Dr/Cr lines, so whether it attracts reverse charge is not known",
            );
        }
    }
    match scope.pack.for_time_of_supply(v.date) {
        Outcome::Value(rules) if rules.has(crate::rcm::INDEX_ID) => Ok(Outcome::Value(())),
        Outcome::Value(_) => refuse(
            "the rule pack has no list of reverse-charge classes on its date, so whether it attracts reverse charge is not known",
        ),
        Outcome::Unsupported(u) => refuse(&u.reason),
    }
}

/// A purchase routed to reverse charge: `Value` when its time of supply is outside `period` or
/// the pack finds it not under reverse charge.
fn composition_rc_payable(scope: &Scope<'_>, v: &Voucher) -> Result<Outcome<()>, GstError> {
    let (period, pack) = (scope.period, scope.pack);
    let masters = &scope.books.masters;
    let Some(tos) = v.rare.supply_date else {
        let in_window = v.date >= lookback_start(period) && v.date <= period.to();
        if in_window || v.rare.payment_date.is_some_and(|d| period.contains(d)) {
            return unsupported(
                "time of supply under reverse charge",
                format!(
                    "{} may be under reverse charge and has no supply date; under CGST Act s.12(3) and s.13(3) its time of supply may fall in this quarter, so set the supply date",
                    label(v)
                ),
            );
        }
        return Ok(Outcome::Value(()));
    };
    if !period.contains(tos) {
        return Ok(Outcome::Value(()));
    }
    let rules = supported!(pack.for_time_of_supply(tos));
    match reverse_charge(v, masters, &rules)? {
        Outcome::Value(RcmLiability::NotApplicable(_)) => {}
        Outcome::Value(RcmLiability::Payable(_)) => {
            return unsupported(
                "reverse charge for a composition taxpayer",
                format!(
                    "{} is under reverse charge; a composition recipient's liability is not computed",
                    label(v)
                ),
            );
        }
        Outcome::Unsupported(u) => {
            return unsupported(
                "reverse charge for a composition taxpayer",
                format!(
                    "{}: {}; a composition recipient's liability is not computed",
                    label(v),
                    u.reason
                ),
            );
        }
    }
    Ok(Outcome::Value(()))
}

/// The earliest voucher date, relative to the start of the period, whose reverse-charge time of
/// supply can fall in the period: the date immediately following sixty days from the invoice
/// (CGST Act s.13(3)(b)) is the 61st day after it.
const RC_LOOKBACK_DAYS: i64 = 61;

/// The first voucher date that [`RC_LOOKBACK_DAYS`] reaches back to from the start of `period`.
fn lookback_start(period: Period) -> Date {
    period
        .from()
        .checked_sub(time::Duration::days(RC_LOOKBACK_DAYS))
        .unwrap_or(period.from())
}

fn add_purchase(
    scope: &Scope<'_>,
    v: &Voucher,
    totals: &mut Totals,
) -> Result<Outcome<()>, GstError> {
    let period = scope.period;
    let may_be_rc = v.reverse_charge
        || touches_period(v, period)
        || (v.rare.supply_date.is_none()
            && v.date >= lookback_start(period)
            && v.date <= period.to());
    if !may_be_rc {
        return Ok(Outcome::Value(()));
    }
    match supported!(route(scope, v)?) {
        Route::Reverse => add_reverse_charge(scope, v, totals),
        Route::Forward => {
            if period.contains(v.date) {
                add_forward_purchase(scope, v, totals)
            } else {
                Ok(Outcome::Value(()))
            }
        }
    }
}

/// Records the first undecided reverse-charge purchase; the forward tables are unaffected.
fn rc_unsupported(slot: &mut Option<Unsupported>, u: Unsupported) {
    if slot.is_none() {
        *slot = Some(u);
    }
}

/// A reverse-charge purchase without a supply date whose time of supply may be in `period`
/// makes both tables `Unsupported`.
fn no_supply_date(v: &Voucher, period: Period, totals: &mut Totals) {
    let in_window = v.date >= lookback_start(period) && v.date <= period.to();
    if in_window || v.rare.payment_date.is_some_and(|d| period.contains(d)) {
        totals.reverse_charge_purchases.push(v.id);
        rc_unsupported(
            &mut totals.rc_unsupported,
            Unsupported {
                what: "time of supply under reverse charge".to_owned(),
                reason: format!(
                    "{} is under reverse charge and has no supply date; under CGST Act s.12(3) and s.13(3) its time of supply may fall in this period, so set the supply date",
                    label(v)
                ),
            },
        );
    }
}

fn add_reverse_charge(
    scope: &Scope<'_>,
    v: &Voucher,
    totals: &mut Totals,
) -> Result<Outcome<()>, GstError> {
    let period = scope.period;
    let Some(tos) = v.rare.supply_date else {
        no_supply_date(v, period, totals);
        return Ok(Outcome::Value(()));
    };
    if !period.contains(tos) {
        return Ok(Outcome::Value(()));
    }
    let rules = match scope.pack.for_time_of_supply(tos) {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => {
            totals.reverse_charge_purchases.push(v.id);
            rc_unsupported(&mut totals.rc_unsupported, u);
            return Ok(Outcome::Value(()));
        }
    };
    let masters = &scope.books.masters;
    let company = &scope.books.company;
    let payable = match reverse_charge_for_company(v, masters, &rules, company)? {
        Outcome::Value(RcmLiability::Payable(p)) => {
            totals.reverse_charge_purchases.push(v.id);
            p
        }
        Outcome::Value(RcmLiability::NotApplicable(_)) => return Ok(Outcome::Value(())),
        Outcome::Unsupported(u) => {
            totals.reverse_charge_purchases.push(v.id);
            let u = Unsupported {
                what: u.what,
                reason: format!("{}: {}", label(v), u.reason),
            };
            rc_unsupported(&mut totals.rc_unsupported, u);
            return Ok(Outcome::Value(()));
        }
    };
    let t = payable.totals;
    let tax = Gstr3bTaxAmounts {
        integrated: t.igst,
        central: t.cgst,
        state_ut: t.sgst.checked_add(t.utgst)?,
        cess: t.cess,
    };
    if totals.rc_unsupported.is_some() {
        return Ok(Outcome::Value(()));
    }
    let inward = &mut totals.inward_rc;
    inward.taxable_value = inward.taxable_value.checked_add(payable.taxable_total)?;
    inward.tax = add_amounts(inward.tax, tax)?;
    inward.vouchers.push(v.id);
    if !payable.marked_on_voucher {
        inward.unmarked.push(v.id);
    }
    if totals.itc_rc_unsupported.is_some() {
        return Ok(Outcome::Value(()));
    }
    match rc_credit(v, &payable, scope, &rules)? {
        Outcome::Value(credit) => {
            if credit.eligible != Gstr3bTaxAmounts::default() {
                totals.itc_rc.itc = add_amounts(totals.itc_rc.itc, credit.eligible)?;
                totals.itc_rc.vouchers.push(v.id);
            }
            totals.itc_rc.not_claimable =
                add_amounts(totals.itc_rc.not_claimable, credit.not_claimable)?;
            totals.itc_rc.permanent_reversal =
                add_amounts(totals.itc_rc.permanent_reversal, credit.reversed)?;
            if let Some(u) = credit.table_4_issue {
                rc_unsupported(&mut totals.table_4_unsupported, u);
            }
        }
        Outcome::Unsupported(u) => {
            let u = Unsupported {
                what: u.what,
                reason: format!("{}: {}", label(v), u.reason),
            };
            rc_unsupported(&mut totals.itc_rc_unsupported, u);
        }
    }
    Ok(Outcome::Value(()))
}

/// Whether the document of a reverse-charge purchase is the supplier's invoice: a registered
/// supplier issues one, while the recipient invoices an unregistered one's supply (s.31(3)(f)).
fn invoiced_by_registered_supplier(v: &Voucher, masters: &Masters) -> bool {
    match masters.party_of_supply(v).map(|p| p.registration) {
        Some(RegistrationType::Regular | RegistrationType::Composition | RegistrationType::Sez) => {
            true
        }
        Some(
            RegistrationType::Unregistered
            | RegistrationType::Consumer
            | RegistrationType::Overseas
            | RegistrationType::Uin,
        )
        | None => false,
    }
}

/// The credit on a reverse-charge purchase, each head rounded once per figure.
fn rc_credit(
    v: &Voucher,
    payable: &RcmPayable,
    scope: &Scope<'_>,
    rules: &RuleSet,
) -> Result<Outcome<RoundedCredit>, GstError> {
    // The credit check reads the supplier's registration: an unregistered supplier's purchase is
    // creditable only under reverse charge, which the liability just found establishes even when
    // the voucher is not marked.
    let marked = Voucher {
        reverse_charge: true,
        ..v.clone()
    };
    let masters = &scope.books.masters;
    let mut split = CreditSplit::default();
    for (k, rc_line) in payable.lines.iter().enumerate() {
        let index = match rc_line.source {
            LineSource::Inventory { index } => supported!(itc_line_index(v, k, index)),
            LineSource::Ledger { ledger } => supported!(purchase_ledger_line(v, ledger, k)),
        };
        let eligibility = supported!(itc_eligibility(
            &marked,
            index,
            &scope.books.company,
            masters,
            rules,
        )?);
        let line = LineTax {
            source: rc_line.source,
            taxability: Taxability::Taxable,
            taxable: rc_line.taxable,
            rate_percent: rc_line.rate_percent,
            cgst: rc_line.cgst,
            sgst: rc_line.sgst,
            utgst: rc_line.utgst,
            igst: rc_line.igst,
            cess: Decimal::ZERO,
        };
        split.add(&eligibility, &line)?;
    }
    // The return is that of the time of supply; the credit is taken no earlier than the entry.
    let taken = v.rare.supply_date.map_or(v.date, |d| d.max(v.date));
    if invoiced_by_registered_supplier(v, masters) && supported!(credit_is_late(scope, v, taken)) {
        return unsupported(
            "GSTR-3B table 4(D)(2) for a reverse-charge purchase",
            "its credit is past the time limit (CGST Act s.16(4)), and how that credit is reported with reverse charge is not worked out; enter 4(D)(2) in the portal by hand",
        );
    }
    let credit = split.rounded(v)?;
    if credit.other_ineligible != Gstr3bTaxAmounts::default() {
        return unsupported(
            "GSTR-3B table 4(D)(2) for a reverse-charge purchase",
            format!(
                "{} is marked as past the time limit for input credit or as received in another State, and how that credit is reported with reverse charge is not worked out; remove the mark or enter 4(D)(2) in the portal by hand",
                label(v)
            ),
        );
    }
    Ok(Outcome::Value(credit))
}

/// The claimable credit the debit note `note` to a supplier takes off 4(A)(5) in the working of its
/// month, for the 180-day rule ([`crate::rule37_settled`]); `Unsupported` where that working is.
pub(crate) fn debit_note_credit(
    books: &Books,
    pack: &RulePack,
    note: &Voucher,
    facts: &ReturnFacts,
) -> Result<Outcome<Gstr3bTaxAmounts>, GstError> {
    let scope = Scope {
        books,
        period: month_containing(note.date)?,
        pack,
        facts,
    };
    let mut totals = Totals::default();
    supported!(add_debit_note(&scope, note, &mut totals)?);
    Ok(Outcome::Value(totals.debit.eligible))
}

/// The claimable input tax credit of one purchase, as the GSTR-3B working of `month` (the month
/// of its voucher date) adds it to 4(A)(5); `None` when the purchase is routed to reverse charge
/// (4(A)(3)). For the 180-day rule (`ledgerly_gst::unpaid_bills`), so both read one figure.
pub(crate) fn purchase_claimable_credit(
    books: &Books,
    pack: &RulePack,
    v: &Voucher,
    month: Period,
    facts: &ReturnFacts,
) -> Result<Outcome<Option<Gstr3bTaxAmounts>>, GstError> {
    let scope = Scope {
        books,
        period: month,
        pack,
        facts,
    };
    match supported!(route(&scope, v)?) {
        Route::Reverse => Ok(Outcome::Value(None)),
        Route::Forward => {
            let mut totals = Totals::default();
            supported!(add_forward_purchase(&scope, v, &mut totals)?);
            Ok(Outcome::Value(Some(totals.itc_all_other)))
        }
    }
}

/// The row of table 5 a purchase line's value goes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Table5 {
    /// Row (a): exempt and nil rated supplies, and the taxable ones of a composition supplier.
    Exempt,
    /// Row (b): supplies not covered by GST.
    NonGst,
}

/// The table 5 row of a line, `None` when it is in none. Row (a) reads "From suppliers under composition scheme, Supplies
/// exempt from tax and Nil rated supplies" (GSTN, "Create and Submit GSTR-3B", read 2026-12-20,
/// tutorial.gst.gov.in): all a composition supplier's supplies, and the exempt and nil rated
/// supplies of any supplier. A taxable line from an unregistered supplier is neither, and no
/// source read puts it in table 5, so it is left out.
fn table_5_row(supplier: Option<NoTaxSupplier>, taxability: Taxability) -> Option<Table5> {
    match (supplier, taxability) {
        (_, Taxability::NonGst) => Some(Table5::NonGst),
        (_, Taxability::Exempt | Taxability::NilRated)
        | (Some(NoTaxSupplier::Composition), Taxability::Taxable) => Some(Table5::Exempt),
        (Some(NoTaxSupplier::Unregistered) | None, Taxability::Taxable) => None,
    }
}

/// The heads that place a purchase in table 5's inter-State or intra-State column.
///
/// An inter-State purchase from a composition supplier is refused, naming the voucher: the
/// product lists it as an exception whose resolution is to correct the State, registration type or
/// GSTIN (<https://help.tallysolutions.com/purchase-composition-dealers-interstate/>, read
/// 2026-12-20).
fn table_5_heads(
    scope: &Scope<'_>,
    v: &Voucher,
    priced: &Priced,
    supplier: Option<NoTaxSupplier>,
) -> Result<Outcome<TaxHeads>, GstError> {
    match supplier {
        // The breakup's heads of an unregistered supplier may be a placeholder.
        Some(NoTaxSupplier::Unregistered) => {
            match purchase_heads(v, &scope.books.masters, &scope.books.company)? {
                Outcome::Value(h) => Ok(Outcome::Value(h)),
                Outcome::Unsupported(u) => unsupported(
                    "GSTR-3B table 5",
                    format!(
                        "{} has an exempt, nil rated or non-GST value from an unregistered supplier, and its table 5 column cannot be told: {}",
                        label(v),
                        u.reason
                    ),
                ),
            }
        }
        Some(NoTaxSupplier::Composition) => match priced.breakup.heads {
            TaxHeads::Igst => unsupported(
                "GSTR-3B table 5",
                format!(
                    "{} is an inter-State purchase from a composition supplier, who may not make inter-State supplies; correct the supplier's State or registration, or the place of supply",
                    label(v)
                ),
            ),
            heads @ (TaxHeads::CgstSgst | TaxHeads::CgstUtgst) => Ok(Outcome::Value(heads)),
        },
        None => Ok(Outcome::Value(priced.breakup.heads)),
    }
}

fn add_forward_purchase(
    scope: &Scope<'_>,
    v: &Voucher,
    totals: &mut Totals,
) -> Result<Outcome<()>, GstError> {
    let priced = supported!(price(scope, v)?);
    let masters = &scope.books.masters;
    let no_tax = no_tax_supplier(v, masters)?;
    let mut split = CreditSplit::default();
    for (k, (position, line_tax)) in priced
        .positions
        .iter()
        .zip(&priced.breakup.lines)
        .enumerate()
    {
        // table 5: the value of the lines that bear no tax, by the voucher's heads
        if let Some(row) = table_5_row(no_tax, line_tax.taxability) {
            let heads = supported!(table_5_heads(scope, v, &priced, no_tax)?);
            let slot = match row {
                Table5::NonGst => &mut totals.inward_exempt.non_gst,
                Table5::Exempt => &mut totals.inward_exempt.exempt_nil_composition,
            };
            add_inter_intra(slot, heads, line_tax.taxable)?;
            continue;
        }
        // A supplier that charges no tax gives no credit and has no input tax to place.
        if no_tax.is_some() {
            continue;
        }
        let index = supported!(itc_line_index(v, k, *position));
        let eligibility = supported!(itc_eligibility(
            v,
            index,
            &scope.books.company,
            masters,
            &priced.rules,
        )?);
        let restricted = received_in_other_state(scope, v, priced.breakup.heads)
            || supported!(credit_is_late(scope, v, v.date));
        match &eligibility {
            ItcEligibility::Eligible
            | ItcEligibility::Blocked { .. }
            | ItcEligibility::Ineligible {
                cause:
                    IneligibleCause::Marked
                    | IneligibleCause::MarkedTimeLimit
                    | IneligibleCause::MarkedPlaceOfSupply,
                ..
            } if restricted => split.add_other(line_tax)?,
            ItcEligibility::Eligible
            | ItcEligibility::Blocked { .. }
            | ItcEligibility::Ineligible { .. } => split.add(&eligibility, line_tax)?,
        }
    }
    let credit = split.rounded(v)?;
    if credit.eligible != Gstr3bTaxAmounts::default() {
        totals.itc_all_other = add_amounts(totals.itc_all_other, credit.eligible)?;
        totals.itc_vouchers.push(v.id);
    }
    totals.itc_not_claimable = add_amounts(totals.itc_not_claimable, credit.not_claimable)?;
    totals.itc_permanent_reversal = add_amounts(totals.itc_permanent_reversal, credit.reversed)?;
    totals.itc_available_all_other = add_amounts(totals.itc_available_all_other, credit.in_4a)?;
    totals.itc_other_ineligible =
        add_amounts(totals.itc_other_ineligible, credit.other_ineligible)?;
    if let Some(u) = credit.table_4_issue {
        rc_unsupported(&mut totals.table_4_unsupported, u);
    }
    Ok(Outcome::Value(()))
}

/// Whether the credit of a purchase is taken after its s.16(4) limit in the return that holds
/// `taken` (module docs, *Time limit of the credit*). `false` when the purchase has no
/// supplier's invoice date.
fn credit_is_late(scope: &Scope<'_>, v: &Voucher, taken: Date) -> Outcome<bool> {
    let Some(invoice) = v.reference_date else {
        return Outcome::Value(false);
    };
    match credit_timing(invoice, taken, scope.facts) {
        Outcome::Value(timing) => Outcome::Value(match timing {
            CreditTiming::Late => true,
            CreditTiming::InTime => false,
        }),
        Outcome::Unsupported(u) => {
            Outcome::unsupported(u.what, format!("{}: {}", label(v), u.reason))
        }
    }
}

/// Whether the purchase is an intra-State supply received in a State other than its place of
/// supply: the credit is then not available (Circular 170/02/2022-GST para 4.3 A and F). The
/// supplier's State equals the place of supply under CGST and SGST (or UTGST), so the recipient
/// is in another State when the company's registration is elsewhere.
fn received_in_other_state(scope: &Scope<'_>, v: &Voucher, heads: TaxHeads) -> bool {
    match heads {
        TaxHeads::Igst => false,
        TaxHeads::CgstSgst | TaxHeads::CgstUtgst => {
            let own = scope.books.company.registrations.first().map(|r| r.state);
            match (v.place_of_supply, own) {
                (Some(place), Some(own_state)) => place != own_state,
                (None, _) | (_, None) => false,
            }
        }
    }
}

fn row(field: Gstr3bField, books: Paise, portal: Paise) -> Result<ComparisonRow, GstError> {
    Ok(ComparisonRow {
        field,
        books,
        portal,
        difference: books.checked_sub(portal)?,
    })
}

/// Table 4 from the working's figures (Circular 170/02/2022-GST para 4.3, module docs).
fn table_4(
    w: &Gstr3bWorking,
    unplaced: Option<Unsupported>,
    ineligible_other: Gstr3bTaxAmounts,
) -> Result<Outcome<ItcTable4>, GstError> {
    let rc = match &w.itc_reverse_charge {
        Outcome::Value(rc) => rc,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u.clone())),
    };
    if let Some(u) = unplaced {
        return Ok(Outcome::Unsupported(u));
    }
    let reverse_charge = add_amounts(rc.itc, rc.permanent_reversal)?;
    let all_other = w.itc_available_all_other;
    let reversed_permanently = add_amounts(rc.permanent_reversal, w.itc_permanent_reversal)?;
    let net_before_4b2 = sub_amounts(
        add_amounts(reverse_charge, all_other)?,
        reversed_permanently,
    )?;
    let not_yet = || Outcome::unsupported("GSTR-3B table 4(B)(2)", "not yet worked out");
    Ok(Outcome::Value(ItcTable4 {
        reverse_charge,
        all_other,
        reversed_permanently,
        net_before_4b2,
        reversed_other: Gstr3bTaxAmounts::default(),
        reclaimed: Gstr3bTaxAmounts::default(),
        ineligible_other,
        reversed_rule_37: not_yet(),
        reclaimable: not_yet(),
    }))
}

fn compare(
    working: &Gstr3bWorking,
    portal: &Gstr3bPortalValues,
) -> Result<Vec<ComparisonRow>, GstError> {
    let books_out = working.outward_tax;
    let portal_out = portal.outward_tax;
    // The portal's 4(A)(5) includes ineligible credit (Circular 170/02/2022-GST para 4.3 A).
    // A reclaim by journal is added to 4(A)(5) on the portal too (round s93).
    let books_itc = match &working.itc_table_4 {
        Outcome::Value(t) => add_amounts(working.itc_available_all_other, t.reclaimed)?,
        Outcome::Unsupported(_) => working.itc_available_all_other,
    };
    let portal_itc = portal.itc_all_other;
    Ok(vec![
        row(
            Gstr3bField::OutwardTaxableValue,
            working.outward_taxable_value,
            portal.outward_taxable_value,
        )?,
        row(
            Gstr3bField::OutwardIntegrated,
            books_out.integrated,
            portal_out.integrated,
        )?,
        row(
            Gstr3bField::OutwardCentral,
            books_out.central,
            portal_out.central,
        )?,
        row(
            Gstr3bField::OutwardStateUt,
            books_out.state_ut,
            portal_out.state_ut,
        )?,
        row(Gstr3bField::OutwardCess, books_out.cess, portal_out.cess)?,
        row(
            Gstr3bField::ItcIntegrated,
            books_itc.integrated,
            portal_itc.integrated,
        )?,
        row(
            Gstr3bField::ItcCentral,
            books_itc.central,
            portal_itc.central,
        )?,
        row(
            Gstr3bField::ItcStateUt,
            books_itc.state_ut,
            portal_itc.state_ut,
        )?,
        row(Gstr3bField::ItcCess, books_itc.cess, portal_itc.cess)?,
    ])
}
