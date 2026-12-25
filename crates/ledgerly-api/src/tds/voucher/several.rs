//! Several natures of payment in one voucher, and TDS on an item (purchase) invoice (round s110).
//!
//! Each provision has its own charge: 1961 ss.194C, 194H, 194J, 194Q and the rest each deduct on
//! "any sum" of their own kind, with their own limit and rate, and the 2025 Act keeps them as
//! separate serial numbers of the Table in s.393(1). So a bill whose lines are of several natures
//! is worked nature by nature: its own base, the year's earlier sums of that nature, the limit,
//! the rate and the rounding to the paisa. The party's credit falls by the sum of the taxes, and
//! each nature's tax is credited to its duty ledger (one line for each ledger).
//!
//! An item invoice is worked when it is a purchase, on the purchase ledger lines its stock lines
//! add up to; the GST is on ledgers of its own and is not in the base, as on a bill without items.
//! The product's help records the purchase of goods with its stock items and the TDS on the same
//! voucher, "with or without inventory", the tax being on the value above Rs 50 lakh
//! (<https://help.tallysolutions.com/tds-on-purchase-of-goods-under-section-194q/>, updated
//! 1 Dec 2026, read 2026-12-21). The rates, the limit and who is a buyer are the rule pack's
//! (1961 s.194Q, 2025 s.393(1) Table Sl. 8(ii)).
//!
//! Refused:
//!
//! * an item invoice with some items on a ledger with a nature of payment and others on one
//!   without, a contract with its material shown separately among them. The 2025 Act
//!   leaves the material's value out only where it was purchased from the customer or its
//!   associate (Note to Sl. 6(i) and s.402(47)(e), read 2026-12-25 in the Gazette print at
//!   <https://resource.cdn.icai.org/87647dtc-aps2139-inceome-tax-act-2025.pdf>), and the books do
//!   not say from whom it was; the 1961 text could not be opened.
//! * a purchase return or any other item voucher that credits such a ledger: the tax already
//!   deducted is still to be paid ([`super::RETURNED`]).
//! * several natures to a party outside India: its details give one kind of income.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{LedgerId, Outcome, Paise, SignedAmount, Unsupported};
use ledgerly_model::{BaseVoucherKind, Books, LedgerLine, Voucher};
use ledgerly_tds::{
    DeductionStatus, EarlierCredit, TdsInput, TdsNature, TdsWorking, deduct_tds,
    deduct_tds_on_goods, transporter_working,
};

use super::advance::stored_advance_tds;
use super::cover::{CreditBook, settle};
use super::{RETURNED, TDS_WORKING_KEY, duty_ledger, json, signed, voucher_ref};
use crate::error::ApiError;
use crate::tds::masters::TdsLedgerRole;

/// The TDS workings stored with a voucher, one for each nature of payment, in the order of the
/// natures; `Err` holds the text that could not be read. A voucher of one nature holds the
/// working itself, as before round s110; one of several holds a list.
pub fn stored_tds_workings(voucher: &Voucher) -> Option<Result<Vec<TdsWorking>, String>> {
    voucher.rare.extra.get(TDS_WORKING_KEY).map(|s| {
        if s.trim_start().starts_with('[') {
            serde_json::from_str(s)
        } else {
            serde_json::from_str(s).map(|w| vec![w])
        }
        .map_err(|_| s.clone())
    })
}

/// The stored workings, or none when there are none or they cannot be read.
pub(crate) fn readable_workings(voucher: &Voucher) -> Vec<TdsWorking> {
    stored_tds_workings(voucher)
        .and_then(Result::ok)
        .unwrap_or_default()
}

/// The text stored under [`TDS_WORKING_KEY`] for `workings`.
pub(super) fn workings_text(workings: &[TdsWorking]) -> Result<String, ApiError> {
    match workings {
        [one] => json(one),
        several => json(&several),
    }
}

fn add(a: Paise, b: Paise) -> Result<Paise, ApiError> {
    Ok(a.checked_add(b).map_err(ledgerly_tds::TdsError::from)?)
}

/// The sum a working was made on, before the part a taxed advance covered left its base.
fn worked_sum(w: &TdsWorking) -> Result<Paise, ApiError> {
    let mut sum = w.base;
    if w.status == DeductionStatus::Deducted {
        for c in w.advance_cover.iter().filter(|c| c.taxed) {
            sum = add(sum, c.amount)?;
        }
    }
    Ok(sum)
}

/// The sums of `v` by nature of payment (an advance payment's own sum is not among them unless
/// it was worked).
///
/// A voucher worked for TDS keeps the natures of its stored workings, so giving a ledger another
/// nature later does not move its old bills. A ledger given its first nature after the voucher
/// was saved adds its sum: the workings then still agree with today's lines, and the rest is
/// new. A voucher with no working (saved before the ledger had a nature, entered by hand, or
/// imported) has only today's natures to go by, and is read with them.
pub(super) fn sums_by_nature(
    v: &Voucher,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
) -> Result<BTreeMap<TdsNature, Paise>, ApiError> {
    let mut today: BTreeMap<TdsNature, Paise> = BTreeMap::new();
    for line in &v.ledger_lines {
        if let Some(TdsLedgerRole::Expense { nature }) = roles.get(&line.ledger) {
            let sum = today.entry(*nature).or_insert(Paise::ZERO);
            *sum = add(*sum, signed(line)?)?;
        }
    }
    // An advance's working is on the payment itself; `advance_amount` adds its sum.
    if stored_advance_tds(v).is_some() {
        return Ok(today);
    }
    let mut worked: BTreeMap<TdsNature, Paise> = BTreeMap::new();
    for w in readable_workings(v) {
        let sum = worked.entry(w.nature).or_insert(Paise::ZERO);
        *sum = add(*sum, worked_sum(&w)?)?;
    }
    if worked.is_empty() || worked.iter().all(|(n, sum)| today.get(n) == Some(sum)) {
        return Ok(today);
    }
    Ok(worked)
}

/// Whether the vouchers in the books already caught up the sum of `nature` on each voucher: the
/// (voucher, nature) pairs of their catch-up lines.
pub(super) fn caught_up<'a>(
    vouchers: impl Iterator<Item = &'a Voucher>,
) -> BTreeSet<(String, TdsNature)> {
    let mut out = BTreeSet::new();
    for v in vouchers {
        for w in readable_workings(v) {
            out.extend(w.catch_up.into_iter().map(|c| (c.id, w.nature)));
        }
    }
    out
}

/// Whether `v` itself deducted tax on its sum of `nature`, when `several` says it has sums of
/// more than one. With one nature any TDS line is that nature's. With several, the workings say
/// which; without any (a voucher entered by hand or imported), a duty ledger kept for one nature
/// is that nature's alone, and one for any nature is taken as every nature's.
pub(super) fn deducted_on(
    v: &Voucher,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    nature: TdsNature,
    several: bool,
) -> bool {
    let stored = readable_workings(v);
    let worked = stored
        .iter()
        .any(|w| w.nature == nature && w.status == DeductionStatus::Deducted);
    if several && !stored.is_empty() {
        return worked;
    }
    worked
        || v.ledger_lines.iter().any(|l| match roles.get(&l.ledger) {
            Some(TdsLedgerRole::Duty { nature: Some(n) }) => !several || *n == nature,
            Some(TdsLedgerRole::Duty { nature: None }) => true,
            Some(TdsLedgerRole::Deductee { .. } | TdsLedgerRole::Expense { .. }) | None => false,
        })
}

/// One nature of a voucher, ready to be worked.
pub(super) struct Part {
    pub input: TdsInput,
    pub book: CreditBook,
    /// For the purchase of goods, how much of the year's excess the earlier bills took tax on.
    pub goods: Option<Paise>,
    /// Whether the party is a contractor whose transporter's declaration is held for the year.
    pub transporter: bool,
}

impl Part {
    /// The engine's working of this part.
    fn work(&self) -> Result<Outcome<TdsWorking>, ApiError> {
        if self.transporter {
            return Ok(transporter_working(&self.input)?);
        }
        deduct(&self.input, self.goods)
    }
}

/// The engine's working of `input`; `goods` as in [`Part`].
pub(super) fn deduct(
    input: &TdsInput,
    goods: Option<Paise>,
) -> Result<Outcome<TdsWorking>, ApiError> {
    Ok(match goods {
        Some(taxed) => deduct_tds_on_goods(input, taxed)?,
        None => deduct_tds(input)?,
    })
}

/// Works every part of `voucher`. Where the law gives two natures one limit (2025 s.393(1) Table
/// Sl. 6(iii)), each part also sees the other's sum on this voucher, as deducted when that part
/// deducts, so the shared limit is refused exactly as it is between two vouchers.
pub(super) fn work_parts(
    voucher: &Voucher,
    mut parts: Vec<Part>,
) -> Result<Outcome<Vec<TdsWorking>>, ApiError> {
    if parts.len() > 1 {
        let mut alone = Vec::new();
        for p in &parts {
            match p.work()? {
                Outcome::Value(w) => alone.push(w),
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            }
        }
        for p in &mut parts {
            for other in alone.iter().filter(|w| w.nature != p.input.nature) {
                see_other(&mut p.input.earlier, voucher, other);
                for alt in &mut p.book.alts {
                    see_other(&mut alt.earlier, voucher, other);
                }
            }
        }
    }
    let mut out = Vec::new();
    for p in parts {
        let worked = match p.work()? {
            Outcome::Value(w) => w,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        match settle(voucher, &p.input, worked, p.book, p.goods)? {
            Outcome::Value(w) => out.push(w),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
    }
    Ok(Outcome::Value(out))
}

/// Adds `other`, the working of another nature on this voucher, to the sums `earlier` holds: its
/// own sum, and the earlier bills it catches up as deducted.
fn see_other(earlier: &mut Vec<EarlierCredit>, voucher: &Voucher, other: &TdsWorking) {
    for c in &other.catch_up {
        for e in earlier
            .iter_mut()
            .filter(|e| e.nature == other.nature && e.id == c.id)
        {
            e.tds_deducted = true;
        }
    }
    earlier.push(EarlierCredit {
        id: voucher_ref(voucher.id),
        date: voucher.date,
        nature: other.nature,
        amount: other.base,
        tds_deducted: other.status == DeductionStatus::Deducted,
    });
}

/// The credits to the duty ledgers for `workings`: one line for each ledger, in the order of the
/// natures. With several natures each working is marked with its duty ledger, so that a ledger
/// that takes several can be told apart later. `Err` holds the refusal when a nature has none.
pub(super) fn duty_lines(
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    workings: &mut [TdsWorking],
) -> Result<Result<Vec<LedgerLine>, Unsupported>, ApiError> {
    let several = workings.len() > 1;
    let mut lines: Vec<LedgerLine> = Vec::new();
    for w in workings.iter_mut().filter(|w| !w.total_tax.is_zero()) {
        let Some(duty) = duty_ledger(roles, w.nature) else {
            return Ok(Err(Unsupported {
                what: "No TDS duty ledger".to_owned(),
                reason: format!(
                    "Create a ledger with type of duty TDS for {} (or for any nature).",
                    w.nature.label()
                ),
            }));
        };
        w.duty_ledger = several.then_some(duty);
        if let Some(line) = lines.iter_mut().find(|l| l.ledger == duty) {
            line.amount.amount = add(line.amount.amount, w.total_tax)?;
        } else {
            lines.push(LedgerLine {
                ledger: duty,
                amount: SignedAmount::cr(w.total_tax),
                bills: Vec::new().into(),
                cost: Vec::new().into(),
                rare: ledgerly_model::LineRare::new(),
            });
        }
    }
    Ok(Ok(lines))
}

/// What a voucher's stock lines mean for TDS.
pub(super) enum ItemLines {
    /// The invoice is worked on its ledger lines.
    Work,
    /// The voucher posts nothing to the party (an order, a goods note, a stock voucher).
    NothingCredited,
}

/// Whether a stock line of `v` is on a ledger with a nature of payment. Only then does [`item_lines`] have anything to read.
pub(super) fn has_marked_items(v: &Voucher, roles: &BTreeMap<LedgerId, TdsLedgerRole>) -> bool {
    v.inventory_lines
        .iter()
        .filter_map(|l| l.ledger)
        .any(|l| matches!(roles.get(&l), Some(TdsLedgerRole::Expense { .. })))
}

/// Reads the stock lines of `v`, some of them marked (see the module's text).
pub(super) fn item_lines(
    books: &Books,
    v: &Voucher,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
) -> Result<Outcome<ItemLines>, ApiError> {
    match books.masters.voucher_types.get(&v.type_id).map(|t| t.base) {
        Some(BaseVoucherKind::Purchase) => check_purchase(books, v, roles),
        Some(
            BaseVoucherKind::SalesOrder
            | BaseVoucherKind::PurchaseOrder
            | BaseVoucherKind::ReceiptNote
            | BaseVoucherKind::DeliveryNote
            | BaseVoucherKind::RejectionIn
            | BaseVoucherKind::RejectionOut
            | BaseVoucherKind::StockJournal
            | BaseVoucherKind::PhysicalStock,
        ) => Ok(Outcome::Value(ItemLines::NothingCredited)),
        Some(
            BaseVoucherKind::Contra
            | BaseVoucherKind::Payment
            | BaseVoucherKind::Receipt
            | BaseVoucherKind::Journal
            | BaseVoucherKind::Sales
            | BaseVoucherKind::CreditNote
            | BaseVoucherKind::DebitNote
            | BaseVoucherKind::Memorandum
            | BaseVoucherKind::ReversingJournal,
        )
        | None => Ok(Outcome::unsupported(
            "TDS on an item invoice that is not a purchase",
            format!(
                "Tax is worked out on the purchase that credits the party. {RETURNED} Enter the \
                 return with its items on a ledger without a nature of payment: it is then saved \
                 as typed."
            ),
        )),
    }
}

fn check_purchase(
    books: &Books,
    v: &Voucher,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
) -> Result<Outcome<ItemLines>, ApiError> {
    let mut on_items: BTreeMap<LedgerId, Paise> = BTreeMap::new();
    for line in &v.inventory_lines {
        let Some(ledger) = line.ledger else {
            return Ok(Outcome::unsupported(
                "TDS on an item invoice",
                "A stock line names no purchase ledger, so its nature of payment is not known.",
            ));
        };
        let sum = on_items.entry(ledger).or_insert(Paise::ZERO);
        *sum = add(*sum, line.amount)?;
    }
    for (ledger, total) in on_items {
        let name = books
            .masters
            .ledgers
            .get(&ledger)
            .map_or_else(|| format!("ledger {}", ledger.0), |l| l.name.clone());
        match roles.get(&ledger) {
            Some(TdsLedgerRole::Expense { .. }) => {}
            Some(TdsLedgerRole::Deductee { .. } | TdsLedgerRole::Duty { .. }) | None => {
                return Ok(Outcome::unsupported(
                    format!("TDS on an item invoice with items on {name}"),
                    "Other items of this invoice have a nature of payment and these have none, so \
                     whether tax is due on them is not known. Give the ledger its nature of \
                     payment (purchase of goods, for example), or enter the items on their own \
                     invoice. In a contractor's bill, material shown separately is left out of the \
                     tax only when the contractor made the goods from material bought from your \
                     company or its associate: enter such a bill as a voucher with ledger lines, \
                     the material on this ledger. In any other works contract the whole bill is \
                     taxed: give this ledger the contractor's nature of payment.",
                ));
            }
        }
        let mut posted = Paise::ZERO;
        for line in v.ledger_lines.iter().filter(|l| l.ledger == ledger) {
            posted = add(posted, signed(line)?)?;
        }
        if posted != total {
            return Ok(Outcome::unsupported(
                format!("TDS on an item invoice: {name}"),
                "The items on this ledger do not add up to its line on the voucher, so the \
                 amount tax is worked on is not known. Enter the bill as a voucher with ledger \
                 lines.",
            ));
        }
    }
    Ok(Outcome::Value(ItemLines::Work))
}
