//! The deduction (TDS) or collection (TCS) on one voucher.
//!
//! The product's pages (help.tallysolutions.com/tally/record-tds-on-expenses/ and
//! /tcs-transactions-tally/, read 2026-11-29) record TDS on a purchase or journal that credits
//! a "TDS deductable" party and debits an expense ledger with a nature of payment: the TDS duty
//! ledger is credited and the party's credit falls by the tax. TCS on a sale debits the buyer
//! with the tax and credits the TCS duty ledger. The figures come from `ledgerly-tds`; this
//! module only reads the voucher's shape and the earlier vouchers.
//!
//! Supported shape (anything else is `Unsupported`):
//! * TDS: one credit line on a deductee ledger, debit lines on expense ledgers of one or more
//!   natures of payment. The base of each nature is its expense lines (before GST, the product's
//!   "assessable value"). A purchase entered as an item invoice is worked on its purchase ledger
//!   lines (the `several` module).
//! * TCS: one debit line on a buyer ledger; credit lines on goods ledgers of one nature and on
//!   tax ledgers only. The base is the buyer's debit before TCS, the amount payable by the buyer
//!   (1961 s.206C(1); 2025 s.394(1)).
//! * TCS at receipt on the sale of goods (1961 s.206C(1H), to 31-3-2025): a receipt voucher
//!   crediting one buyer whose receipts collect TCS, and debiting one cash or bank ledger. The
//!   base is the buyer's credit; the TCS duty ledger is credited and the cash or bank debit rises
//!   by the tax (help.tallysolutions.com/tally/tcs-on-advance-receipts/, read 2026-11-30).

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{
    DrCr, FinancialYear, LedgerId, Outcome, Paise, SignedAmount, Unsupported, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, Books, ForexTarget, LedgerLine, LineForex, TaxLedgerKind, Voucher,
    VoucherStatus,
};
use ledgerly_tds::{
    DeducteeType, DeductionStatus, EarlierCredit, LATER_BILLS, LowerCertificate,
    NonResidentAnswers, NonResidentInput, RateBasis, ReceiptTcsInput, TCS_BY_HAND, TDS_BY_HAND,
    TcsAbroadInput, TcsInput, TcsNature, TcsStatus, TcsWorking, TdsInput, TdsNature, TdsWorking,
    collect_tcs, collect_tcs_abroad, collect_tcs_on_receipt, deduct_non_resident,
};

mod advance;
mod alter;
mod cover;
mod goods;
mod gst;
mod made;
mod refund;
mod several;

use advance::{ADVANCE_NATURES, advance_amount, shape_of};
pub use advance::{ADVANCE_TDS_KEY, AdvanceTds, stored_advance_gst, stored_advance_tds};
pub(crate) use alter::{caught_up_guard, paid_by};
pub(crate) use cover::advance_in_use_guard;
use cover::{credit_book, move_credit, shift_credit};
pub use refund::{ADVANCE_REPAID_KEY, PaidBackQuestion, paid_back_text, stored_paid_back};
pub(crate) use several::readable_workings;
pub use several::stored_tds_workings;
use several::{
    Part, caught_up, deducted_on, duty_lines, sums_by_nature, work_parts, workings_text,
};

use super::TaxKind;
use super::masters::{
    GoodsCertificate, NatureCertificate, ReceiptCollection, TcsLedgerRole, TdsLedgerRole,
};
use crate::error::ApiError;
use crate::facade::Api;

/// `Voucher::extra` key of the stored TDS working (JSON of [`TdsWorking`]).
pub const TDS_WORKING_KEY: &str = "tds.working";

/// Where a sum to a non-resident is worked from.
const NON_RESIDENT_CITATION: &str = "Income-tax Act 1961 s.195 / 2025 s.393(2) Table Sl. 17; \
     First Schedule Part II and the Health and Education Cess of the Finance (No. 2) Act 2024, \
     the Finance Act 2025 and the Finance Act 2026";
/// `Voucher::extra` key of the stored TCS working (JSON of [`TcsWorking`]).
pub const TCS_WORKING_KEY: &str = "tcs.working";

/// The one TDS working stored with a voucher, if any; `Err` holds the text that could not be read
/// as one, which a voucher of several natures always gives: [`stored_tds_workings`] reads both.
pub fn stored_tds_working(voucher: &Voucher) -> Option<Result<TdsWorking, String>> {
    voucher
        .rare
        .extra
        .get(TDS_WORKING_KEY)
        .map(|s| serde_json::from_str(s).map_err(|_| s.clone()))
}

/// The TCS working stored with a voucher, if any; `Err` holds the text that could not be read.
pub fn stored_tcs_working(voucher: &Voucher) -> Option<Result<TcsWorking, String>> {
    voucher
        .rare
        .extra
        .get(TCS_WORKING_KEY)
        .map(|s| serde_json::from_str(s).map_err(|_| s.clone()))
}

/// Whether a voucher is in the books for TDS/TCS (regular or post-dated, not optional or
/// cancelled).
pub(crate) fn counts(v: &Voucher) -> bool {
    match v.status {
        VoucherStatus::Regular | VoucherStatus::PostDated => true,
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    }
}

fn signed(line: &LedgerLine) -> Result<Paise, ApiError> {
    Ok(line
        .amount
        .to_signed()
        .map_err(ledgerly_tds::TdsError::from)?)
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "returned straight from functions that answer a Result"
)]
fn unsupported<T>(what: &str, reason: impl Into<String>) -> Result<Outcome<T>, ApiError> {
    Ok(Outcome::unsupported(what, reason))
}

/// A voucher's foreign amounts after its ledger lines were cut down to `kept` (the old positions
/// of the lines left, in order): each line and bill target moves to its line's new position;
/// item targets stay. `None` when a line taken off holds a foreign amount, which would otherwise
/// be left pointing at whatever line moved into its place.
fn remap_forex(forex: &[LineForex], kept: &[usize]) -> Option<Vec<LineForex>> {
    let new_line = |old: u32| -> Option<u32> {
        let at = kept
            .iter()
            .position(|&k| u32::try_from(k).ok() == Some(old))?;
        u32::try_from(at).ok()
    };
    forex
        .iter()
        .map(|f| {
            let target = match f.target {
                ForexTarget::Line(i) => ForexTarget::Line(new_line(i)?),
                ForexTarget::Bill(i, b) => ForexTarget::Bill(new_line(i)?, b),
                ForexTarget::Item(i) => ForexTarget::Item(i),
            };
            Some(LineForex {
                target,
                amount: f.amount,
            })
        })
        .collect()
}

/// What taking the duty lines off a voucher came to.
enum Stripped {
    /// Done (or nothing to take off).
    Done,
    /// A duty line is a debit, or the party line has several bills or would turn negative.
    CannotRework,
    /// A duty line holds an amount in a foreign currency.
    ForeignOnDutyLine,
}

impl Stripped {
    /// The refusal `apply_tds` or `apply_tcs` gives (`tax` is "TDS" or "TCS"), or `None` when
    /// done.
    fn refusal<T>(self, tax: &str) -> Option<Outcome<T>> {
        match self {
            Self::Done => None,
            Self::CannotRework => Some(Outcome::unsupported(
                format!("{tax} line that cannot be re-worked"),
                format!("Remove the {tax} line by hand and apply {tax} again."),
            )),
            Self::ForeignOnDutyLine => Some(Outcome::unsupported(
                format!("{tax} line in a foreign currency"),
                format!(
                    "The {tax} line holds an amount in a foreign currency, so it cannot be worked \
                     again; remove the {tax} line by hand and apply {tax} again."
                ),
            )),
        }
    }
}

/// Removes lines on duty ledgers and gives their credit back to the line at `party`.
fn strip_duty_lines(
    voucher: &mut Voucher,
    is_duty: &dyn Fn(LedgerId) -> bool,
    party: usize,
    party_side: DrCr,
) -> Result<Stripped, ApiError> {
    let mut stripped = Paise::ZERO;
    let mut kept = Vec::new();
    for (i, line) in voucher.ledger_lines.iter().enumerate() {
        if i != party && is_duty(line.ledger) {
            if line.amount.side != DrCr::Cr {
                return Ok(Stripped::CannotRework);
            }
            stripped = stripped
                .checked_add(line.amount.amount)
                .map_err(ledgerly_tds::TdsError::from)?;
        } else {
            kept.push(i);
        }
    }
    if stripped.is_zero() {
        return Ok(Stripped::Done);
    }
    let Some(forex) = remap_forex(&voucher.rare.forex, &kept) else {
        return Ok(Stripped::ForeignOnDutyLine);
    };
    let new_party_index = kept.iter().position(|&i| i == party);
    voucher.ledger_lines = kept
        .iter()
        .filter_map(|&i| voucher.ledger_lines.get(i).cloned())
        .collect();
    voucher.rare.forex = forex.into();
    let Some(p) = new_party_index.and_then(|i| voucher.ledger_lines.get_mut(i)) else {
        return Ok(Stripped::CannotRework);
    };
    // A TDS credit came off the party's credit; a TCS credit was added to the buyer's debit.
    let delta = match party_side {
        DrCr::Cr => stripped,
        DrCr::Dr => stripped
            .checked_neg()
            .map_err(ledgerly_tds::TdsError::from)?,
    };
    let moved = match party_side {
        DrCr::Cr => move_credit(p, delta)?,
        DrCr::Dr => shift_party(p, delta)?,
    };
    Ok(if moved {
        Stripped::Done
    } else {
        Stripped::CannotRework
    })
}

/// `voucher` as it was before saving worked its TDS and TCS out: the duty lines given back to the
/// line they came off or were added to, and the workings and the answers about an advance
/// dropped. A copy of a voucher starts from this, and saving it works the tax out for the copy.
/// A tax line entered by hand, with no working, stays. `Unsupported` when the line to give a tax
/// back to cannot be told.
pub(crate) fn before_tax(
    books: &Books,
    mut voucher: Voucher,
) -> Result<Outcome<Voucher>, ApiError> {
    for (key, kind, tax, side) in [
        (TDS_WORKING_KEY, TaxLedgerKind::Tds, "TDS", DrCr::Cr),
        (TCS_WORKING_KEY, TaxLedgerKind::Tcs, "TCS", DrCr::Dr),
    ] {
        if voucher.rare.extra.remove(key).is_none() {
            continue;
        }
        let is_duty = |l: LedgerId| {
            let ledger = books.masters.ledgers.get(&l);
            ledger.and_then(|l| l.tax).is_some_and(|t| t.kind == kind)
        };
        if !voucher.ledger_lines.iter().any(|l| is_duty(l.ledger)) {
            continue;
        }
        let raised: Vec<usize> = voucher
            .ledger_lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.amount.side == side && !is_duty(l.ledger))
            .map(|(i, _)| i)
            .collect();
        let [raised] = raised[..] else {
            return unsupported(
                &format!("copying a voucher with {tax}"),
                format!(
                    "The {tax} on it cannot be taken back off: which line it changed cannot be \
                     told. Enter the new voucher by itself."
                ),
            );
        };
        if let Some(refused) = strip_duty_lines(&mut voucher, &is_duty, raised, side)?.refusal(tax)
        {
            return Ok(refused);
        }
    }
    voucher.rare.extra.remove(ADVANCE_TDS_KEY);
    voucher.rare.extra.remove(ADVANCE_REPAID_KEY);
    Ok(Outcome::Value(voucher))
}

/// Adds `delta` to the party line's amount on its own side (negative lowers it), and to its one
/// bill allocation. `false` when the line has several bill allocations or would turn negative.
fn shift_party(line: &mut LedgerLine, delta: Paise) -> Result<bool, ApiError> {
    let new = line
        .amount
        .amount
        .checked_add(delta)
        .map_err(ledgerly_tds::TdsError::from)?;
    if new.is_negative() || line.bills.len() > 1 {
        return Ok(false);
    }
    line.amount.amount = new;
    if let Some(bill) = line.bills.first_mut() {
        if bill.amount.side != line.amount.side {
            return Ok(false);
        }
        bill.amount.amount = bill
            .amount
            .amount
            .checked_add(delta)
            .map_err(ledgerly_tds::TdsError::from)?;
    }
    Ok(true)
}

/// The refusal when TCS has changed the rupee amount of the line it raises (the buyer, or the cash
/// or bank line of a receipt) and that line or one of its bills holds an amount in a foreign
/// currency (round s51): the tax is worked in rupees, and how the foreign amount moves with it
/// is not built, so the foreign amount would be left stale (and the voucher refused later by the
/// engine's foreign currency check with a reason about the rate). A voucher whose raised line is
/// back at its rupee amount (a re-save with the same tax) keeps its foreign amount as entered.
fn foreign_raised_line_moved(
    voucher: &Voucher,
    raised: LedgerId,
    before: Option<SignedAmount>,
) -> Option<Unsupported> {
    let at = voucher
        .ledger_lines
        .iter()
        .position(|l| l.ledger == raised)?;
    let line = voucher.ledger_lines.get(at)?;
    if Some(line.amount) == before {
        return None;
    }
    let at = u32::try_from(at).ok()?;
    let foreign = voucher.rare.forex.iter().any(|f| match f.target {
        ForexTarget::Line(i) | ForexTarget::Bill(i, _) => i == at,
        ForexTarget::Item(_) => false,
    });
    foreign.then(|| Unsupported {
        what: "TCS on an amount in a foreign currency".to_owned(),
        reason: "TCS is worked and added in rupees, and how the amount in the foreign currency \
                 on the same line moves with it is not built; enter the sale in rupees."
            .to_owned(),
    })
}

/// A bill returned after its TDS was deducted leaves the tax to be paid. "Every person responsible
/// for deduction ... shall pay the amount so deducted ... to the credit of the Central Government"
/// (2025 s.397(3)(a), Gazette copy at
/// <https://resource.cdn.icai.org/87647dtc-aps2139-inceome-tax-act-2025.pdf>; 1961 s.200(1) alike,
/// as ICAI gives it at <https://resource.cdn.icai.org/88894bos-aps2299-m3-ch13.pdf>, 13.6.3), with nothing said of a bill reversed before the deposit. For goods returned for money the tax
/// "may be adjusted against the next purchase from the same seller" (CBDT Circular 13/2021, as ICAI
/// sets it out at <https://resource.cdn.icai.org/94601bos-aps5939-ch13.pdf>, 13.67; both read
/// 2026-12-21): a later deduction falls, and this one stands. That adjustment is not built.
pub(super) const RETURNED: &str = "Tax already deducted is still to be paid when the bill is \
     returned (1961 s.200(1); 2025 s.397(3)(a)), so it is not taken back here. For goods, it may \
     be adjusted against the next purchase from the same seller (CBDT Circular 13/2021), which is \
     not worked out.";

/// TDS facts read off a voucher.
#[derive(Clone)]
struct TdsShape {
    party_index: usize,
    party: LedgerId,
    /// The nature being worked, and its sum: the first of `parts`, or the one [`Self::each`] gives.
    nature: TdsNature,
    base: Paise,
    /// Every nature on the voucher with its sum, in the order of the natures.
    parts: Vec<(TdsNature, Paise)>,
    /// On an advance payment, the cash or bank line (its index and ledger) the tax is taken off.
    bank: Option<(usize, LedgerId)>,
}

impl TdsShape {
    /// The shape once for each nature on the voucher, with that nature and its sum.
    fn each(&self) -> Vec<TdsShape> {
        self.parts
            .iter()
            .map(|(nature, base)| TdsShape {
                nature: *nature,
                base: *base,
                ..self.clone()
            })
            .collect()
    }
}

/// Whether a party debited with `debit` was credited with a bill before the TDS on the voucher
/// came off it: the tax exceeds the debit (a small bill that crossed the year's limit, whose tax
/// on the earlier bills is more than the bill; see [`cover::move_credit`]).
fn owes_the_tax(
    v: &Voucher,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    debit: Paise,
) -> Result<bool, ApiError> {
    let mut tax = Paise::ZERO;
    for line in &v.ledger_lines {
        if line.amount.side == DrCr::Cr
            && matches!(roles.get(&line.ledger), Some(TdsLedgerRole::Duty { .. }))
        {
            tax = tax
                .checked_add(line.amount.amount)
                .map_err(ledgerly_tds::TdsError::from)?;
        }
    }
    Ok(tax > debit)
}

fn tds_shape(
    v: &Voucher,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
) -> Result<Outcome<Option<TdsShape>>, ApiError> {
    let mut natures: BTreeMap<TdsNature, Paise> = BTreeMap::new();
    let mut parties = Vec::new();
    for (i, line) in v.ledger_lines.iter().enumerate() {
        match roles.get(&line.ledger) {
            Some(TdsLedgerRole::Expense { nature }) => {
                let base = natures.entry(*nature).or_insert(Paise::ZERO);
                *base = base
                    .checked_add(signed(line)?)
                    .map_err(ledgerly_tds::TdsError::from)?;
            }
            Some(TdsLedgerRole::Deductee { .. }) => parties.push(i),
            Some(TdsLedgerRole::Duty { .. }) | None => {}
        }
    }
    let parts: Vec<(TdsNature, Paise)> = natures.into_iter().collect();
    let Some(&(nature, base)) = parts.first() else {
        return Ok(Outcome::Value(None));
    };
    if parts.iter().any(|(_, b)| b.is_zero() || b.is_negative()) {
        return unsupported(
            "TDS on a credit to a nature-of-payment ledger",
            format!(
                "{RETURNED} Enter the return on a ledger with no nature of payment: it is then \
                 saved as typed."
            ),
        );
    }
    let [party_index] = parties[..] else {
        return unsupported(
            "TDS without one deductee",
            "The voucher needs exactly one ledger marked TDS deductable (the party).",
        );
    };
    let Some(line) = v.ledger_lines.get(party_index) else {
        return unsupported("TDS without one deductee", "The party line is missing.");
    };
    if line.amount.side != DrCr::Cr && !owes_the_tax(v, roles, line.amount.amount)? {
        return unsupported(
            "TDS where the party is debited",
            "TDS on advances and at payment is not built; deduct on the bill that credits the \
             party.",
        );
    }
    Ok(Outcome::Value(Some(TdsShape {
        party_index,
        party: line.ledger,
        nature,
        base,
        parts,
        bank: None,
    })))
}

/// The earlier sums to `party` this year, by nature, with whether tax was deducted on them. The
/// natures are those each voucher was worked with ([`several::sums_by_nature`]).
fn earlier_credits(
    books: &Books,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    current: &Voucher,
    party: LedgerId,
) -> Result<Vec<EarlierCredit>, ApiError> {
    let year = FinancialYear::containing(current.date)
        .and_then(FinancialYear::period)
        .map_err(ledgerly_tds::TdsError::from)?;
    let caught_up = caught_up(
        books
            .vouchers
            .values()
            .filter(|v| counts(v) && v.id != current.id),
    );
    let mut out = Vec::new();
    for v in books.vouchers.values() {
        if !counts(v) || v.id == current.id || !year.contains(v.date) || v.date > current.date {
            continue;
        }
        if !v.ledger_lines.iter().any(|l| l.ledger == party) {
            continue;
        }
        let mut by_nature = sums_by_nature(v, roles)?;
        if let Some((nature, amount)) = advance_amount(books, roles, v, party)? {
            let e = by_nature.entry(nature).or_insert(Paise::ZERO);
            *e = e
                .checked_add(amount)
                .map_err(ledgerly_tds::TdsError::from)?;
        }
        let id = voucher_ref(v.id);
        let several = by_nature.len() > 1;
        for (nature, amount) in by_nature {
            if amount.is_negative() || amount.is_zero() {
                continue;
            }
            let deducted =
                caught_up.contains(&(id.clone(), nature)) || deducted_on(v, roles, nature, several);
            out.push(EarlierCredit {
                id: id.clone(),
                date: v.date,
                nature,
                amount,
                tds_deducted: deducted,
            });
        }
    }
    Ok(out)
}

/// The voucher `id` as the Day Book lists it: its type and number (`Journal J/1`), its date when it
/// has no number, and the id alone when the books do not hold it.
#[must_use]
pub fn shown_name(books: &Books, id: VoucherId) -> String {
    let Some(v) = books.vouchers.get(&id) else {
        return voucher_ref(id);
    };
    let kind = books.masters.voucher_types.get(&v.type_id);
    let kind = kind.map_or("", |t| t.name.as_str());
    match v.number.as_deref() {
        Some(number) => format!("{kind} {number}"),
        None => format!("{kind} of {}", v.date),
    }
}

/// Which voucher a working's catch-up line is of: its id in the file, which no screen shows
/// ([`Api::tds_workings_to_show`] names the bills).
#[must_use]
pub fn voucher_ref(id: VoucherId) -> String {
    id.0.to_string()
}

/// Where a party's address puts it, for TDS and for a TCS statement's field 31.
pub(crate) enum Residence {
    /// India, or no country given.
    India,
    /// A country on the list other than India.
    Outside,
    /// A name not on the country list: neither taken as India nor as outside it.
    Unlisted(String),
}

/// Where `party`'s address puts it (an empty country is India).
pub(crate) fn residence(books: &Books, party: LedgerId) -> Residence {
    let Some(country) = books
        .masters
        .ledgers
        .get(&party)
        .and_then(|l| l.party.as_ref())
        .map(|p| p.address.country.trim())
        .filter(|c| !c.is_empty())
    else {
        return Residence::India;
    };
    match ledgerly_model::country::country_code(country) {
        Some("IN") => Residence::India,
        Some(_) => Residence::Outside,
        None => Residence::Unlisted(country.to_owned()),
    }
}

/// 1961 s.206CCA(3)'s proviso (as substituted from 1-4-2023; the section is omitted from
/// 1-4-2025) leaves out of "specified person" a non-resident without a permanent establishment
/// in India, which the books do not record: a buyer outside India answered "specified person:
/// Yes" for the year is refused (round s63, coordinator ruling).
fn specified_buyer_abroad<T>(
    books: &Books,
    party: LedgerId,
    date: time::Date,
    specified: Option<bool>,
) -> Option<Outcome<T>> {
    if date >= SALE_OF_GOODS_OMITTED || specified != Some(true) {
        return None;
    }
    match residence(books, party) {
        Residence::India => None,
        Residence::Outside | Residence::Unlisted(_) => Some(Outcome::unsupported(
            "TCS at the s.206CCA rate on a buyer outside India",
            format!(
                "The buyer's address is not in India, and a party outside India is a specified \
                 person under s.206CCA only if it has a permanent establishment in India, which \
                 is not recorded. If the buyer is in India, correct the address. {TCS_BY_HAND}"
            ),
        )),
    }
}

/// The refusal for a party whose country name is not on the list.
fn unlisted_country<T>(name: &str) -> Result<Outcome<T>, ApiError> {
    unsupported(
        "TDS for a party whose country is not on the list",
        format!(
            "The party's country \"{name}\" is not on the country list, so it cannot be told \
             whether the sum goes to a resident or to a party outside India (s.195). Choose the \
             country from the list in the party's address."
        ),
    )
}

/// The facts of a deductee outside India that the s.195 working reads besides the books.
#[derive(Clone, Copy)]
struct NonResidentFacts {
    deductee: DeducteeType,
    pan_furnished: bool,
    answers: NonResidentAnswers,
    non_filer: Option<bool>,
}

/// The s.195 (2025 s.393(2) Sl. 17) working for a voucher whose party's address is outside
/// India. Every nature of payment in the pack (s.194A, 194C, 194H, 194J, 194Q, 194R, 194S)
/// deducts on a sum paid to a resident, so the nature of the expense ledger does not apply.
fn non_resident_working(
    books: &Books,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    voucher: &Voucher,
    shape: &TdsShape,
    year: FinancialYear,
    facts: NonResidentFacts,
) -> Result<Outcome<Vec<TdsWorking>>, ApiError> {
    let period = year.period().map_err(ledgerly_tds::TdsError::from)?;
    let year_so_far = earlier_credits(books, roles, voucher, shape.party)?
        .iter()
        .filter(|e| period.contains(e.date) && e.date <= voucher.date)
        .try_fold(Paise::ZERO, |acc, e| acc.checked_add(e.amount))
        .map_err(ledgerly_tds::TdsError::from)?;
    let year_total = year_so_far
        .checked_add(shape.base)
        .map_err(ledgerly_tds::TdsError::from)?;
    let input = NonResidentInput {
        date: voucher.date,
        deductee: facts.deductee,
        amount: shape.base,
        pan_furnished: facts.pan_furnished,
        year_so_far,
        answers: facts.answers,
        non_filer: facts.non_filer,
    };
    Ok(deduct_non_resident(&input)?.map(|w| {
        vec![TdsWorking {
            regime: w.regime,
            nature: shape.nature,
            section: w.provision.clone(),
            citation: NON_RESIDENT_CITATION.to_owned(),
            deductee: facts.deductee,
            rate: w.rate,
            // Without a PAN the deduction is under s.206AA(1) (2025 Act s.397(2)(b)(i)), at the
            // higher of the rates in force and 20% (round s55); the row reports it so.
            rate_basis: if w.without_pan {
                RateBasis::NoPan
            } else {
                RateBasis::Normal
            },
            certificate: None,
            base: shape.base,
            year_total,
            tax_on_bill: w.total,
            catch_up: Vec::new(),
            total_tax: w.total,
            status: DeductionStatus::Deducted,
            non_resident: Some(w),
            advance_cover: Vec::new(),
            open_advances: Vec::new(),
            duty_ledger: None,
            taxed: None,
            paid_back: None,
        }]
    }))
}

/// TDS on a voucher with amounts in a foreign currency. Income-tax Rules, rule 207
/// (incometaxindia.gov.in/w/rule-207-1, read 2026-12-07 by rounds s49 and s51): sub-rule (1)
/// values income payable in foreign currency at the State Bank of India's telegraphic transfer
/// buying rate on the date tax is to be deducted (the last published rate where none is published
/// that day); sub-rule (2) applies it only to income payable to an assessee outside India, or to
/// or by a unit in an International Financial Services Centre. For a deductee in India the rule
/// names no rate (round s51). For one outside India the rate is kept beside the rate of exchange
/// (round s50), but how the party's foreign amount falls once tax in rupees is taken off it is
/// not in the product's TDS pages (read 2026-12-07 by round s50) and is not built.
fn foreign_currency_refusal<T>(outside_india: bool) -> Result<Outcome<T>, ApiError> {
    if outside_india {
        unsupported(
            "TDS on amounts in a foreign currency",
            "Income-tax Rules, rule 207 works the deduction on the rupee value at the State Bank \
             of India's telegraphic transfer buying rate on the date tax is to be deducted (kept \
             on the Rates of exchange card); taking the tax in rupees off the party's amount in \
             the foreign currency is not built yet. Enter the voucher in rupees.",
        )
    } else {
        unsupported(
            "TDS on amounts in a foreign currency",
            "Income-tax Rules, rule 207 values a sum in a foreign currency at the State Bank of \
             India's telegraphic transfer buying rate only for a deductee outside India or a unit \
             in an International Financial Services Centre; for this party the Rules read name no \
             rate, and taking tax in rupees off the party's amount in the foreign currency is not \
             built either. Enter the voucher in rupees.",
        )
    }
}

fn books_or<T>(api: &Api) -> Result<Result<Books, Outcome<T>>, ApiError> {
    Ok(match api.books()? {
        Outcome::Value(b) => Ok(b),
        Outcome::Unsupported(u) => Err(Outcome::Unsupported(u)),
    })
}

impl Api {
    /// The TDS working for `voucher` as it stands, or `None` when no line is on a
    /// nature-of-payment ledger. Lines already on TDS duty ledgers are ignored. `Unsupported`
    /// for a voucher of several natures: [`Api::tds_workings`] gives one working for each.
    ///
    /// # Errors
    /// [`ApiError::Store`], [`ApiError::BadSetting`] or [`ApiError::Tds`].
    pub fn tds_working(&self, voucher: &Voucher) -> Result<Outcome<Option<TdsWorking>>, ApiError> {
        let mut workings = match self.tds_workings(voucher)? {
            Outcome::Value(w) => w,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if workings.len() > 1 {
            return unsupported(
                "One TDS working for several natures of payment",
                "The voucher has a working for each nature of payment.",
            );
        }
        Ok(Outcome::Value(workings.pop()))
    }

    /// As [`Api::tds_workings`], for a person to read: each earlier bill caught up is named by its
    /// voucher type and number, as the Day Book lists it, in place of its id in the file (round
    /// s111). Not for storing.
    ///
    /// # Errors
    /// As [`Api::tds_workings`].
    pub fn tds_workings_to_show(
        &self,
        voucher: &Voucher,
    ) -> Result<Outcome<Vec<TdsWorking>>, ApiError> {
        let mut all = match self.tds_workings(voucher)? {
            Outcome::Value(all) => all,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        for c in all.iter_mut().flat_map(|w| &mut w.catch_up) {
            if let Some(v) = books.vouchers.values().find(|v| voucher_ref(v.id) == c.id) {
                c.id = shown_name(&books, v.id);
            }
        }
        Ok(Outcome::Value(all))
    }

    /// The TDS workings for `voucher` as it stands, one for each nature of payment on it, in the
    /// order of the natures; empty when no line is on a nature-of-payment ledger. Lines already on
    /// TDS duty ledgers are ignored.
    ///
    /// # Errors
    /// [`ApiError::Store`], [`ApiError::BadSetting`] or [`ApiError::Tds`].
    #[allow(
        clippy::too_many_lines,
        reason = "the facts of the voucher gathered in one place, one after the other"
    )]
    pub fn tds_workings(&self, voucher: &Voucher) -> Result<Outcome<Vec<TdsWorking>>, ApiError> {
        let roles = self.tds_ledger_roles()?;
        let books = match books_or(self)? {
            Ok(b) => b,
            Err(o) => return Ok(o),
        };
        let shape = match shape_of(self, voucher, &roles)? {
            Outcome::Value(Some(s)) => s,
            Outcome::Value(None) => return Ok(Outcome::Value(Vec::new())),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut natures = Vec::new();
        for one in shape.each() {
            match credit_book(&books, &roles, voucher, &one)? {
                Outcome::Value(book) => natures.push((one, book)),
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            }
        }
        let Some(deductor) = self.deductor_details(TaxKind::Tds)? else {
            return unsupported(
                "TDS not enabled",
                "Enable TDS for the company with its TAN, deductor type and person responsible.",
            );
        };
        let Some(TdsLedgerRole::Deductee {
            deductee,
            certificates,
            age,
            non_filer_years,
            non_resident,
        }) = roles.get(&shape.party)
        else {
            return unsupported("TDS without one deductee", "The party is not a deductee.");
        };
        let pan_furnished = party_has_pan(&books, shape.party);
        // The buyer answer is kept per financial year, by its first calendar year.
        let year = FinancialYear::containing(voucher.date).map_err(ledgerly_tds::TdsError::from)?;
        let non_filer = non_filer_years.get(&year.start.year()).copied();
        let in_foreign_currency = !voucher.rare.forex.is_empty();
        match residence(&books, shape.party) {
            Residence::India if in_foreign_currency => return foreign_currency_refusal(false),
            Residence::India => {}
            Residence::Outside if in_foreign_currency => return foreign_currency_refusal(true),
            Residence::Outside if shape.parts.len() > 1 => {
                return unsupported(
                    "TDS on several natures of payment to a party outside India",
                    "The party's details give one kind of income for all its sums, and these \
                     lines are of several. Enter one voucher for each.",
                );
            }
            Residence::Outside => {
                let facts = NonResidentFacts {
                    deductee: *deductee,
                    pan_furnished,
                    answers: *non_resident,
                    non_filer,
                };
                return non_resident_working(&books, &roles, voucher, &shape, year, facts);
            }
            Residence::Unlisted(name) => return unlisted_country(&name),
        }
        let transporter = pan_furnished
            && self
                .tds_transporters()?
                .get(&shape.party)
                .is_some_and(|years| years.contains(&year.start.year()));
        let mut parts = Vec::new();
        for (one, mut book) in natures {
            let goods = if deductor.buyer_years.get(&year.start.year()) == Some(&true) {
                match goods::excess_taxed(
                    &books,
                    one.nature,
                    voucher.date,
                    &book.earlier,
                    &book.used_up,
                )? {
                    Outcome::Value(taxed) => {
                        goods::other_reading(&books, one.nature, voucher.date, taxed, &mut book)?;
                        taxed
                    }
                    Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
                }
            } else {
                None
            };
            let certificate = certificates
                .iter()
                .find(|c| c.nature == one.nature && c.certificate.covers(voucher.date))
                .map(|c| c.certificate.clone());
            parts.push(Part {
                input: TdsInput {
                    date: voucher.date,
                    nature: one.nature,
                    deductor: deductor.status,
                    deductee: *deductee,
                    pan_furnished,
                    certificate,
                    amount: one.base,
                    earlier: std::mem::take(&mut book.earlier),
                    buyer: deductor.buyer_years.get(&year.start.year()).copied(),
                    bank_payer: deductor.bank,
                    senior_citizen: age.senior_citizen(voucher.date)?,
                    non_filer,
                },
                book,
                goods,
                transporter: transporter && one.nature == TdsNature::Contractor,
            });
        }
        let worked = work_parts(voucher, parts)?;
        if let Outcome::Value(workings) = &worked
            && let Some(u) = caught_up_under_certificate(workings, certificates)
        {
            return Ok(Outcome::Unsupported(u));
        }
        Ok(worked)
    }

    /// `voucher` with its TDS applied: earlier TDS lines are taken out, the tax of each nature of
    /// payment is credited to the TDS duty ledger for it, the party's credit falls by the tax, and
    /// the workings are stored under [`TDS_WORKING_KEY`]. A voucher with no nature-of-payment line
    /// comes back unchanged.
    ///
    /// # Errors
    /// As [`Api::tds_working`].
    #[allow(
        clippy::too_many_lines,
        reason = "the steps that put the tax on a voucher, in their order"
    )]
    pub fn apply_tds(&self, mut voucher: Voucher) -> Result<Outcome<Voucher>, ApiError> {
        let roles = self.tds_ledger_roles()?;
        let shape = match shape_of(self, &voucher, &roles)? {
            Outcome::Value(Some(s)) => s,
            Outcome::Value(None) => {
                if let Some(u) = self.against_advance_refusal(&voucher, &roles)? {
                    return Ok(Outcome::Unsupported(u));
                }
                let advance = match self.pays_a_deductee_in_advance(&voucher, &roles)? {
                    Outcome::Value(a) => a,
                    Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
                };
                if advance {
                    return unsupported(
                        "TDS on an advance payment",
                        format!(
                            "The Income-tax Act deducts at credit or payment, whichever is \
                             earlier, so a payment to a deductee before the bill carries the \
                             deduction. Give the payment an Advance reference and choose the \
                             nature of payment for it (worked for {ADVANCE_NATURES}), allocate it \
                             against the party's bill, or record it after the bill."
                        ),
                    );
                }
                voucher.rare.extra.remove(TDS_WORKING_KEY);
                voucher.rare.extra.remove(ADVANCE_TDS_KEY);
                voucher.rare.extra.remove(ADVANCE_REPAID_KEY);
                return Ok(Outcome::Value(voucher));
            }
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let is_duty = |l: LedgerId| matches!(roles.get(&l), Some(TdsLedgerRole::Duty { .. }));
        // The tax comes off the party's credit on a bill, and off the cash or bank credit on an
        // advance payment.
        let (raised_index, raised) = shape.bank.unwrap_or((shape.party_index, shape.party));
        if let Some(refused) =
            strip_duty_lines(&mut voucher, &is_duty, raised_index, DrCr::Cr)?.refusal("TDS")
        {
            return Ok(refused);
        }
        let mut workings = match self.tds_workings(&voucher)? {
            Outcome::Value(w) => w,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if workings.is_empty() {
            return Ok(Outcome::Value(voucher));
        }
        let lines = match duty_lines(&roles, &mut workings)? {
            Ok(lines) => lines,
            Err(u) => return Ok(Outcome::Unsupported(u)),
        };
        if !lines.is_empty() {
            let total = lines
                .iter()
                .try_fold(Paise::ZERO, |t, l| t.checked_add(l.amount.amount))
                .map_err(ledgerly_tds::TdsError::from)?;
            let items = !voucher.inventory_lines.is_empty();
            let party_index = voucher.ledger_lines.iter().position(|l| l.ledger == raised);
            let Some(party) = party_index.and_then(|i| voucher.ledger_lines.get_mut(i)) else {
                return unsupported("TDS without one deductee", "The party line is missing.");
            };
            let lowered = total.checked_neg().map_err(ledgerly_tds::TdsError::from)?;
            // On an advance the tax comes off the cash or bank line, which is never debited by it.
            let taken = if shape.bank.is_some() || items {
                shift_credit(party, lowered)?
            } else {
                move_credit(party, lowered)?
            };
            if !taken {
                return unsupported(
                    "TDS that cannot be taken off the line it lowers",
                    format!(
                        "The tax is {} and cannot be taken off the line as it stands. When the \
                         tax is more than a bill (a bill that crosses the year's limit also \
                         carries the tax on the earlier ones), enter the bill as a voucher with \
                         ledger lines and give the party's line one New Ref for the whole \
                         amount: the voucher then debits the party with the rest. When the line \
                         has several bill references, leave one New Ref of at least the tax \
                         among them. An advance smaller than its tax cannot be paid net of it.",
                        total.to_rupees()
                    ),
                );
            }
        }
        for line in lines {
            voucher.push_ledger_line(line);
        }
        // An answer no working used is not kept: nothing the party paid back is in these sums.
        if workings.iter().all(|w| w.paid_back.is_none()) {
            voucher.rare.extra.remove(ADVANCE_REPAID_KEY);
        }
        voucher
            .rare
            .extra
            .insert(TDS_WORKING_KEY.to_owned(), workings_text(&workings)?);
        Ok(Outcome::Value(voucher))
    }

    /// The TCS working for `voucher` as it stands, or `None` when no line is on a goods ledger.
    ///
    /// # Errors
    /// [`ApiError::Store`], [`ApiError::BadSetting`] or [`ApiError::Tds`].
    pub fn tcs_working(&self, voucher: &Voucher) -> Result<Outcome<Option<TcsWorking>>, ApiError> {
        let roles = self.tcs_ledger_roles()?;
        let books = match books_or(self)? {
            Ok(b) => b,
            Err(o) => return Ok(o),
        };
        let shape = match tcs_shape(voucher, &roles, &books)? {
            Outcome::Value(Some(s)) => s,
            Outcome::Value(None) => return Ok(Outcome::Value(None)),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if self.deductor_details(TaxKind::Tcs)?.is_none() {
            return unsupported(
                "TCS not enabled",
                "Enable TCS for the company with its TAN, collector type and person responsible.",
            );
        }
        let Some(TcsLedgerRole::Buyer {
            buyer,
            manufacturing_declaration,
            certificates,
            sale_of_goods,
            non_filer_years,
        }) = roles.get(&shape.party)
        else {
            return unsupported("TCS without one buyer", "The party is not a TCS buyer.");
        };
        if let Some(no) =
            receipt_collects_instead(shape.bank.is_none(), *sale_of_goods, voucher.date)
        {
            return Ok(no);
        }
        let pan_furnished = party_has_pan(&books, shape.party);
        let certificate = covering_certificate(certificates, shape.nature, voucher.date);
        // The s.206CCA answer is kept per financial year, by its first calendar year.
        let year = FinancialYear::containing(voucher.date).map_err(ledgerly_tds::TdsError::from)?;
        let specified = non_filer_years.get(&year.start.year()).copied();
        if let Some(no) = specified_buyer_abroad(&books, shape.party, voucher.date, specified) {
            return Ok(no);
        }
        let residence = residence(&books, shape.party);
        if shape.bank.is_none() {
            let input = TcsInput {
                date: voucher.date,
                nature: shape.nature,
                buyer: *buyer,
                pan_furnished,
                manufacturing_declaration: *manufacturing_declaration,
                certificate,
                amount: shape.base,
                non_filer: specified,
            };
            return match &residence {
                Residence::India => Ok(collect_tcs(&input)?.map(Some)),
                Residence::Unlisted(name) => tcs_unlisted_country(name),
                Residence::Outside => {
                    self.tcs_working_abroad(voucher, &roles, &books, &input, shape.party)
                }
            };
        }
        let Some(details) = self.deductor_details(TaxKind::Tcs)? else {
            return unsupported("TCS not enabled", "Enable TCS for the company.");
        };
        let input = ReceiptTcsInput {
            date: voucher.date,
            buyer: *buyer,
            pan_furnished,
            seller: details.seller_years.get(&year.start.year()).copied(),
            non_filer: specified,
            buyer_deducted_tds: *sale_of_goods == ReceiptCollection::BuyerDeductsTds,
            certificate,
            earlier: earlier_receipts(&books, voucher, shape.party)?,
            amount: shape.base,
        };
        let worked = collect_tcs_on_receipt(&input)?;
        Ok(match (&residence, worked) {
            (Residence::Outside | Residence::Unlisted(_), Outcome::Value(Some(_))) => {
                tcs_receipt_abroad()
            }
            (Residence::India | Residence::Outside | Residence::Unlisted(_), w) => w,
        })
    }

    /// The TCS working for a sale to `party`, whose address is outside India: the tax of
    /// [`collect_tcs`] with the surcharge and cess on a non-resident buyer, from the buyer's
    /// answers for the financial year and the earlier sales of the year in the books.
    fn tcs_working_abroad(
        &self,
        voucher: &Voucher,
        roles: &BTreeMap<LedgerId, TcsLedgerRole>,
        books: &Books,
        input: &TcsInput,
        party: LedgerId,
    ) -> Result<Outcome<Option<TcsWorking>>, ApiError> {
        let year = FinancialYear::containing(voucher.date)
            .map_err(ledgerly_tds::TdsError::from)?
            .start
            .year();
        let answer = self
            .tcs_surcharge_answers()?
            .get(&party)
            .and_then(|years| years.get(&year))
            .copied();
        let abroad = TcsAbroadInput {
            year_so_far: earlier_tcs_base(books, roles, voucher, party)?,
            within_surcharge_threshold: answer.map(|a| a.within_surcharge_threshold),
            past_threshold: answer.and_then(|a| a.past_threshold),
        };
        Ok(collect_tcs_abroad(input, &abroad)?.map(Some))
    }

    /// `voucher` with its TCS applied: earlier TCS lines are taken out, the buyer is debited with
    /// the tax, the TCS duty ledger is credited, and the working is stored under
    /// [`TCS_WORKING_KEY`].
    ///
    /// # Errors
    /// As [`Api::tcs_working`].
    pub fn apply_tcs(&self, mut voucher: Voucher) -> Result<Outcome<Voucher>, ApiError> {
        let roles = self.tcs_ledger_roles()?;
        let books = match books_or(self)? {
            Ok(b) => b,
            Err(o) => return Ok(o),
        };
        let shape = match tcs_shape(&voucher, &roles, &books)? {
            Outcome::Value(Some(s)) => s,
            Outcome::Value(None) => {
                voucher.rare.extra.remove(TCS_WORKING_KEY);
                return Ok(Outcome::Value(voucher));
            }
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        // A receipt's answer does not depend on its TCS lines: where nothing applies (from
        // 1-4-2025, or not a seller) the receipt is left as entered, with any TCS line on it.
        if shape.bank.is_some() {
            match self.tcs_working(&voucher)? {
                Outcome::Value(Some(_)) => {}
                Outcome::Value(None) => {
                    voucher.rare.extra.remove(TCS_WORKING_KEY);
                    return Ok(Outcome::Value(voucher));
                }
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            }
        }
        let is_duty = |l: LedgerId| matches!(roles.get(&l), Some(TcsLedgerRole::Duty { .. }));
        // On a sale the buyer is debited with the tax; on a receipt, the cash or bank ledger.
        let (raised_index, raised) = shape.bank.unwrap_or((shape.party_index, shape.party));
        let raised_before = voucher.ledger_lines.get(raised_index).map(|l| l.amount);
        if let Some(refused) =
            strip_duty_lines(&mut voucher, &is_duty, raised_index, DrCr::Dr)?.refusal("TCS")
        {
            return Ok(refused);
        }
        let working = match self.tcs_working(&voucher)? {
            Outcome::Value(Some(w)) => w,
            Outcome::Value(None) => {
                return Ok(foreign_raised_line_moved(&voucher, raised, raised_before)
                    .map_or(Outcome::Value(voucher), Outcome::Unsupported));
            }
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if !working.tax.is_zero() {
            let Some(duty) = tcs_duty_ledger(&roles, shape.nature) else {
                return unsupported(
                    "No TCS duty ledger",
                    format!(
                        "Create a ledger with type of duty TCS for {} (or for any nature).",
                        shape.nature.label()
                    ),
                );
            };
            let party_index = voucher.ledger_lines.iter().position(|l| l.ledger == raised);
            let Some(party) = party_index.and_then(|i| voucher.ledger_lines.get_mut(i)) else {
                return unsupported("TCS without one buyer", "The buyer line is missing.");
            };
            if !shift_party(party, working.tax)? {
                return unsupported(
                    "TCS on a buyer line with several bills",
                    "The tax is added to the buyer's debit and to its bill, and with several bills \
                     which one takes it is not known. Leave one bill reference on the buyer's \
                     line.",
                );
            }
            voucher.push_ledger_line(LedgerLine {
                ledger: duty,
                amount: SignedAmount::cr(working.tax),
                bills: Vec::new().into(),
                cost: Vec::new().into(),
                rare: ledgerly_model::LineRare::new(),
            });
        }
        if let Some(u) = foreign_raised_line_moved(&voucher, raised, raised_before) {
            return Ok(Outcome::Unsupported(u));
        }
        voucher
            .rare
            .extra
            .insert(TCS_WORKING_KEY.to_owned(), json(&working)?);
        Ok(Outcome::Value(voucher))
    }

    /// `voucher` with its TDS and then its TCS applied, as the app does on every save. A voucher
    /// with no TDS or TCS ledger comes back unchanged.
    ///
    /// # Errors
    /// As [`Api::apply_tds`] and [`Api::apply_tcs`].
    pub fn apply_tax_at_source(&self, voucher: Voucher) -> Result<Outcome<Voucher>, ApiError> {
        let tcs = self.tcs_ledger_roles()?;
        // A purchase with items is worked by `apply_tds`; TCS on items is not built.
        let on_item = voucher
            .inventory_lines
            .iter()
            .filter_map(|l| l.ledger)
            .any(|l| matches!(tcs.get(&l), Some(TcsLedgerRole::Goods { .. })));
        if on_item {
            return unsupported(
                "TDS or TCS on an item invoice",
                "TCS is worked out on ledger lines only; enter the sale as a voucher with ledger \
                 lines.",
            );
        }
        let voucher = match self.apply_tds(voucher)? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        self.apply_tcs(voucher)
    }
}

/// The refusal when a working catches up an earlier bill that a certificate other than the one it
/// used covered: the bill would be taxed at this bill's rate though the certificate allowed a
/// lower one on its date. Which rate the late deduction takes is not settled by 1961 s.197 (2025
/// s.395(1)), which speaks of the certificate being in force, so it is worked by hand, as is the
/// opposite case ([`ledgerly_tds::deduct_tds`]).
fn caught_up_under_certificate(
    workings: &[TdsWorking],
    certificates: &[NatureCertificate],
) -> Option<Unsupported> {
    workings.iter().find_map(|w| {
        w.catch_up.iter().find_map(|earlier| {
            let c = certificates.iter().find(|c| {
                c.nature == w.nature
                    && c.certificate.covers(earlier.date)
                    && Some(&c.certificate.number) != w.certificate.as_ref()
            })?;
            Some(Unsupported {
                what: format!(
                    "Catch-up on an earlier bill under certificate {}",
                    c.certificate.number
                ),
                reason: format!(
                    "The earlier bill of {} was within the limit and is taxed now, and the \
                     certificate {} at {}% covered its date but not this bill's. Which rate it \
                     takes is not settled. {TDS_BY_HAND} {LATER_BILLS}",
                    earlier.date, c.certificate.number, c.certificate.rate.0
                ),
            })
        })
    })
}

/// The TDS duty ledger for `nature`: one for that nature first, else one for any nature.
fn duty_ledger(roles: &BTreeMap<LedgerId, TdsLedgerRole>, nature: TdsNature) -> Option<LedgerId> {
    let exact = roles.iter().find_map(|(id, r)| match r {
        TdsLedgerRole::Duty { nature: Some(n) } if *n == nature => Some(*id),
        TdsLedgerRole::Duty { .. }
        | TdsLedgerRole::Deductee { .. }
        | TdsLedgerRole::Expense { .. } => None,
    });
    exact.or_else(|| {
        roles.iter().find_map(|(id, r)| match r {
            TdsLedgerRole::Duty { nature: None } => Some(*id),
            TdsLedgerRole::Duty { .. }
            | TdsLedgerRole::Deductee { .. }
            | TdsLedgerRole::Expense { .. } => None,
        })
    })
}

/// The TCS duty ledger for `nature`: one for that nature first, else one for any nature.
fn tcs_duty_ledger(
    roles: &BTreeMap<LedgerId, TcsLedgerRole>,
    nature: TcsNature,
) -> Option<LedgerId> {
    let exact = roles.iter().find_map(|(id, r)| match r {
        TcsLedgerRole::Duty { nature: Some(n) } if *n == nature => Some(*id),
        TcsLedgerRole::Duty { .. } | TcsLedgerRole::Buyer { .. } | TcsLedgerRole::Goods { .. } => {
            None
        }
    });
    exact.or_else(|| {
        roles.iter().find_map(|(id, r)| match r {
            TcsLedgerRole::Duty { nature: None } => Some(*id),
            TcsLedgerRole::Duty { .. }
            | TcsLedgerRole::Buyer { .. }
            | TcsLedgerRole::Goods { .. } => None,
        })
    })
}

struct TcsShape {
    party_index: usize,
    party: LedgerId,
    nature: TcsNature,
    base: Paise,
    /// On a receipt, the cash or bank line (its index and ledger), whose debit takes the tax.
    bank: Option<(usize, LedgerId)>,
}

/// The third proviso to 1961 s.206C(1H) (Act 7 of 2025): no TCS at receipt from this date.
const SALE_OF_GOODS_OMITTED: time::Date = time::macros::date!(2025 - 04 - 01);

impl Api {
    /// Whether `v` is a payment voucher that pays a deductee party in advance (round s45,
    /// coordinator rulings of 2026-12-07): a part of its debit to the party that is not against an
    /// existing bill (no allocation, or an Advance, On Account or New Ref part) and exceeds the
    /// party's credit balance before the voucher. Paying off credit already in the books (whose
    /// TDS was deducted at that credit) is not an advance; s.194C(1) puts the deduction on the
    /// earlier of credit and payment.
    fn pays_a_deductee_in_advance(
        &self,
        v: &Voucher,
        roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    ) -> Result<Outcome<bool>, ApiError> {
        let party = v.ledger_lines.iter().find(|l| {
            matches!(roles.get(&l.ledger), Some(TdsLedgerRole::Deductee { .. }))
                && l.amount.side == DrCr::Dr
                && (l.bills.is_empty()
                    || l.bills
                        .iter()
                        .any(|b| b.kind != ledgerly_model::BillRefKind::Against))
        });
        let Some(party) = party else {
            return Ok(Outcome::Value(false));
        };
        let books = match books_or(self)? {
            Ok(b) => b,
            Err(o) => return Ok(o),
        };
        if books.masters.voucher_types.get(&v.type_id).map(|t| t.base)
            != Some(BaseVoucherKind::Payment)
        {
            return Ok(Outcome::Value(false));
        }
        let paid: Paise = v
            .ledger_lines
            .iter()
            .filter(|l| l.ledger == party.ledger && l.amount.side == DrCr::Dr)
            .try_fold(Paise::ZERO, |t, l| t.checked_add(l.amount.amount))
            .map_err(ledgerly_tds::TdsError::from)?;
        let credit = credit_balance_before(&books, v, party.ledger)?;
        Ok(Outcome::Value(paid > credit))
    }
}

/// The party's credit balance before `current` (its opening, then every counted voucher dated
/// before it, or on its date and entered before it); a debit balance is negative.
fn credit_balance_before(
    books: &Books,
    current: &Voucher,
    party: LedgerId,
) -> Result<Paise, ApiError> {
    let order = |v: &Voucher| (v.date, if v.id.0 == 0 { u64::MAX } else { v.id.0 });
    let signed = |a: &SignedAmount| -> Result<Paise, ApiError> {
        Ok(if a.side == DrCr::Cr {
            a.amount
        } else {
            Paise::ZERO
                .checked_sub(a.amount)
                .map_err(ledgerly_tds::TdsError::from)?
        })
    };
    let mut total = match books.masters.ledgers.get(&party) {
        Some(l) => signed(&l.opening)?,
        None => Paise::ZERO,
    };
    for v in books.vouchers.values() {
        if !counts(v) || v.id == current.id || order(v) >= order(current) {
            continue;
        }
        for line in v.ledger_lines.iter().filter(|l| l.ledger == party) {
            total = total
                .checked_add(signed(&line.amount)?)
                .map_err(ledgerly_tds::TdsError::from)?;
        }
    }
    Ok(total)
}

fn is_receipt(books: &Books, v: &Voucher) -> bool {
    books.masters.voucher_types.get(&v.type_id).map(|t| t.base) == Some(BaseVoucherKind::Receipt)
}

/// The amounts received from `party` on receipt vouchers earlier in the financial year: dated
/// before `current`, or on its date and entered before it (a lower id; a voucher not yet entered,
/// id 0, comes after every voucher of its date).
fn earlier_receipts(books: &Books, current: &Voucher, party: LedgerId) -> Result<Paise, ApiError> {
    let year = FinancialYear::containing(current.date)
        .and_then(FinancialYear::period)
        .map_err(ledgerly_tds::TdsError::from)?;
    let order = |v: &Voucher| (v.date, if v.id.0 == 0 { u64::MAX } else { v.id.0 });
    let mut total = Paise::ZERO;
    for v in books.vouchers.values() {
        if !counts(v)
            || v.id == current.id
            || !year.contains(v.date)
            || order(v) >= order(current)
            || !is_receipt(books, v)
        {
            continue;
        }
        for line in v.ledger_lines.iter().filter(|l| l.ledger == party) {
            if line.amount.side == DrCr::Cr {
                total = total
                    .checked_add(line.amount.amount)
                    .map_err(ledgerly_tds::TdsError::from)?;
            }
        }
    }
    Ok(total)
}

/// The refusal for a sale to a buyer whose receipts for goods collect TCS (s.206C(1H)) before
/// 1-4-2025: a receipt cannot tell which goods it pays for.
fn receipt_collects_instead<T>(
    is_sale: bool,
    sale_of_goods: ReceiptCollection,
    date: time::Date,
) -> Option<Outcome<T>> {
    (is_sale && sale_of_goods != ReceiptCollection::NotApplicable && date < SALE_OF_GOODS_OMITTED)
        .then(|| {
            Outcome::unsupported(
                "TCS on a sale to a buyer collected from at receipt",
                "Before 1-4-2025 s.206C(1H) excludes goods TCS is collected on at sale, but a \
                 receipt from this buyer cannot tell which goods it pays for; record the buyer's \
                 receipts and sales of these goods under a separate ledger.",
            )
        })
}

/// Whether the party's master holds a PAN, typed or inside its GSTIN
/// ([`ledgerly_model::PartyDetails::pan_on_record`]): 1961 s.206AA(1) takes the higher rate only
/// where the PAN has not been furnished.
pub(super) fn party_has_pan(books: &Books, party: LedgerId) -> bool {
    books
        .masters
        .ledgers
        .get(&party)
        .and_then(|l| l.party.as_ref())
        .is_some_and(|p| p.pan_on_record().is_some())
}

/// The buyer's lower-collection certificate for `nature` that covers `date`.
fn covering_certificate(
    certificates: &[GoodsCertificate],
    nature: TcsNature,
    date: time::Date,
) -> Option<LowerCertificate> {
    certificates
        .iter()
        .find(|c| c.nature == nature && c.certificate.covers(date))
        .map(|c| c.certificate.clone())
}

/// The amounts collected on from `party` on sales earlier in the financial year: dated before
/// `current`, or on its date and entered before it.
fn earlier_tcs_base(
    books: &Books,
    roles: &BTreeMap<LedgerId, TcsLedgerRole>,
    current: &Voucher,
    party: LedgerId,
) -> Result<Paise, ApiError> {
    let year = FinancialYear::containing(current.date)
        .and_then(FinancialYear::period)
        .map_err(ledgerly_tds::TdsError::from)?;
    let order = |v: &Voucher| (v.date, if v.id.0 == 0 { u64::MAX } else { v.id.0 });
    let mut total = Paise::ZERO;
    for v in books.vouchers.values() {
        // The sum is the working's own base: the buyer's debit on a saved sale has the tax in it.
        let Some(Ok(working)) = stored_tcs_working(v) else {
            continue;
        };
        if working.status != TcsStatus::Collected
            || !counts(v)
            || v.id == current.id
            || !year.contains(v.date)
            || order(v) >= order(current)
        {
            continue;
        }
        if let Outcome::Value(Some(shape)) = tcs_shape(v, roles, books)?
            && shape.party == party
            && shape.bank.is_none()
        {
            total = total
                .checked_add(working.base)
                .map_err(ledgerly_tds::TdsError::from)?;
        }
    }
    Ok(total)
}

/// The refusal for a TCS buyer whose country name is not on the list.
fn tcs_unlisted_country<T>(name: &str) -> Result<Outcome<T>, ApiError> {
    unsupported(
        "TCS for a buyer whose country is not on the list",
        format!(
            "The buyer's country \"{name}\" is not on the country list, so it cannot be told \
             whether the buyer is resident (the surcharge and cess on a buyer outside India). \
             Choose the country from the list in the buyer's address."
        ),
    )
}

/// The refusal for a receipt for goods from a buyer outside India that would collect TCS.
fn tcs_receipt_abroad() -> Outcome<Option<TcsWorking>> {
    Outcome::unsupported(
        "TCS on a receipt for goods from a buyer outside India",
        "Whether s.206C(1H) collects on goods sold to a buyer outside India is not worked out; \
         save the receipt on another ledger for the buyer, one with no TCS at receipt, with the \
         tax you worked out typed on the TCS ledger.",
    )
}

/// A receipt crediting one buyer whose receipts collect TCS on the sale of goods, or `None`.
fn receipt_shape(
    v: &Voucher,
    roles: &BTreeMap<LedgerId, TcsLedgerRole>,
    books: &Books,
) -> Result<Outcome<Option<TcsShape>>, ApiError> {
    if !is_receipt(books, v) {
        return Ok(Outcome::Value(None));
    }
    let collecting = |l: LedgerId| {
        matches!(
            roles.get(&l),
            Some(TcsLedgerRole::Buyer { sale_of_goods, .. })
                if *sale_of_goods != ReceiptCollection::NotApplicable
        )
    };
    let parties: Vec<usize> = v
        .ledger_lines
        .iter()
        .enumerate()
        .filter(|(_, l)| collecting(l.ledger))
        .map(|(i, _)| i)
        .collect();
    let [party_index] = parties[..] else {
        if parties.is_empty() {
            return Ok(Outcome::Value(None));
        }
        return unsupported(
            "TCS at receipt from several buyers",
            "Enter one receipt for each buyer.",
        );
    };
    let Some(party) = v.ledger_lines.get(party_index) else {
        return unsupported("TCS without one buyer", "The buyer line is missing.");
    };
    if party.amount.side != DrCr::Cr || !v.inventory_lines.is_empty() {
        return unsupported(
            "TCS at receipt on this receipt",
            "The receipt must credit the buyer with the amount received, without items.",
        );
    }
    let mut banks = Vec::new();
    for (i, line) in v.ledger_lines.iter().enumerate() {
        if i == party_index || matches!(roles.get(&line.ledger), Some(TcsLedgerRole::Duty { .. })) {
            continue;
        }
        if line.amount.side == DrCr::Cr {
            return unsupported(
                "TCS at receipt with other credits",
                "The amount received for goods cannot be told apart; enter the other credits on \
                 their own receipt.",
            );
        }
        banks.push((i, line.ledger));
    }
    let [bank] = banks[..] else {
        return unsupported(
            "TCS at receipt without one cash or bank line",
            "The receipt needs exactly one cash or bank ledger debited.",
        );
    };
    Ok(Outcome::Value(Some(TcsShape {
        party_index,
        party: party.ledger,
        nature: TcsNature::SaleOfGoods,
        base: party.amount.amount,
        bank: Some(bank),
    })))
}

fn tcs_shape(
    v: &Voucher,
    roles: &BTreeMap<LedgerId, TcsLedgerRole>,
    books: &Books,
) -> Result<Outcome<Option<TcsShape>>, ApiError> {
    let mut natures = BTreeSet::new();
    let mut parties = Vec::new();
    let mut other_credit = false;
    for (i, line) in v.ledger_lines.iter().enumerate() {
        match roles.get(&line.ledger) {
            Some(TcsLedgerRole::Goods { nature }) => {
                natures.insert(*nature);
            }
            Some(TcsLedgerRole::Buyer { .. }) => parties.push(i),
            Some(TcsLedgerRole::Duty { .. }) => {}
            None => {
                let is_tax = books
                    .masters
                    .ledgers
                    .get(&line.ledger)
                    .is_some_and(|l| l.tax.is_some());
                if line.amount.side == DrCr::Cr && !is_tax {
                    other_credit = true;
                }
            }
        }
    }
    let Some(&nature) = natures.first() else {
        return receipt_shape(v, roles, books);
    };
    if natures.len() > 1 {
        return unsupported(
            "TCS on several natures of goods in one voucher",
            "Enter one voucher for each nature of goods.",
        );
    }
    if other_credit {
        return unsupported(
            "TCS on a sale with other income lines",
            "The amount payable for the TCS goods cannot be told apart; enter the other items \
             on their own voucher.",
        );
    }
    let [party_index] = parties[..] else {
        return unsupported(
            "TCS without one buyer",
            "The voucher needs exactly one ledger marked as a TCS buyer.",
        );
    };
    let Some(line) = v.ledger_lines.get(party_index) else {
        return unsupported("TCS without one buyer", "The buyer line is missing.");
    };
    if line.amount.side != DrCr::Dr {
        return unsupported(
            "TCS where the buyer is credited",
            "TCS on goods is collected on the sale that debits the buyer; at receipt only for \
             the sale of goods (s.206C(1H)), on a receipt without goods ledgers.",
        );
    }
    Ok(Outcome::Value(Some(TcsShape {
        party_index,
        party: line.ledger,
        nature,
        base: line.amount.amount,
        bank: None,
    })))
}

fn json<T: serde::Serialize>(value: &T) -> Result<String, ApiError> {
    serde_json::to_string(value).map_err(|e| ApiError::BadSetting {
        key: TDS_WORKING_KEY.to_owned(),
        value: e.to_string(),
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

    use super::remap_forex;
    use ledgerly_core::{CurrencyId, Decimal, Rate};
    use ledgerly_model::{ForexAmount, ForexTarget, LineForex};

    fn at(target: ForexTarget) -> LineForex {
        LineForex {
            target,
            amount: ForexAmount {
                currency: CurrencyId(1),
                amount: Decimal::new(1000, 0),
                rate: Rate(Decimal::new(83, 0)),
            },
        }
    }

    // provenance: derived: lines 0, 1, 2, 3 with line 1 taken off leave old lines 0, 2, 3 at new
    // positions 0, 1, 2; a foreign amount on old line 2 (and its bill 0) now belongs to line 1,
    // one on old line 3 to line 2; an item target is not a ledger line and keeps its position.
    #[test]
    fn foreign_amounts_follow_their_lines_when_a_line_before_them_is_taken_off() {
        let forex = [
            at(ForexTarget::Line(2)),
            at(ForexTarget::Bill(2, 0)),
            at(ForexTarget::Line(3)),
            at(ForexTarget::Item(1)),
            at(ForexTarget::Line(0)),
        ];
        let moved = remap_forex(&forex, &[0, 2, 3]).unwrap();
        let targets: Vec<ForexTarget> = moved.iter().map(|f| f.target).collect();
        assert_eq!(
            targets,
            vec![
                ForexTarget::Line(1),
                ForexTarget::Bill(1, 0),
                ForexTarget::Line(2),
                ForexTarget::Item(1),
                ForexTarget::Line(0),
            ]
        );
    }

    // provenance: derived: a foreign amount on the line taken off (old line 1) has no line left
    // to belong to, so the voucher cannot be re-worked; the same for a bill on that line.
    #[test]
    fn a_foreign_amount_on_a_line_taken_off_refuses() {
        assert_eq!(remap_forex(&[at(ForexTarget::Line(1))], &[0, 2]), None);
        assert_eq!(remap_forex(&[at(ForexTarget::Bill(1, 0))], &[0, 2]), None);
    }
}
