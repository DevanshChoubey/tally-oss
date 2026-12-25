//! The bill that uses an advance (round s98).
//!
//! The Acts tax a sum once, at the earlier of its credit and its payment (1961 s.194C(1), 2025
//! s.393(1)(c)). A bill set against an advance (Agst Ref on the party's line, naming the
//! advance's reference) is credited with a sum the advance already paid, so:
//!
//! * The thresholds count the sum once. The bill is counted whole; the advance is counted for the
//!   part no bill has used (`AdvanceRest`), and a part of an earlier bill that a taxed advance
//!   paid is kept as its own deducted sum.
//! * Tax is deducted on the bill for the part a taxed advance did not cover, at the rate of the
//!   bill's date (the advance was deducted at the rate of its own date). The single-sum test and
//!   the year's total use the whole bill, so tax on the advance and on the rest add up to the
//!   tax on the whole sum, each deduction rounded to the paisa on its own base (so the two can
//!   differ from one rounding of the whole by a paisa).
//! * A part covered by an advance on which no tax was deducted stays in the bill and is taxed
//!   with it (the advance's sum is counted once, inside the bill).
//!
//! Where the link cannot be told the bill is refused, naming it and the advance: a bill while
//! the party has an advance of the same nature no reference ties to it (set the bill against the
//! advance); a reference carried by another voucher (a payment of the reference, a merged `New`
//! reference); an advance of another nature or dated after the bill; more set against an advance
//! than it paid; more set against the bill than its amount before GST.
//!
//! Two advances with one reference are one open sum in the bill-wise details. Where both are of
//! one nature and one financial year and tax was deducted on both, a bill set against the
//! reference has had its tax deducted whichever of the two paid it, so it is worked, taking the
//! older advance first (round s111). Where they differ, or no tax was deducted, which advance the
//! bill used changes the tax or the row it is reported on, and the bill is refused.
//!
//! What the party paid back of an advance (the `refund` module) is no longer open for a bill, and
//! the advance stays a sum of its year. Whether the part paid back is still counted is not said by
//! the Acts, so the sums of the year are worked both ways, and where the tax differs the person says
//! which (`refund`; `settle`).
//!
//! A party's open advance that the bill is not set against does not refuse the bill when the
//! credit's bill-wise details say so (only `New` and `Against` references): the bill is taxed in
//! full, the advance stays a sum of its own, and the working names it. With no bill-wise details,
//! or with an `On Account` part, the link is not known and the bill is refused.
//!
//! An advance paid in an earlier financial year and set against a bill of a later one is worked
//! twice: with the part it covers counted towards the new year's limits, and left out. The tax
//! of the two readings must agree, or the bill is refused (`settle`).

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{
    Date, DrCr, FinancialYear, LedgerId, Outcome, Paise, RoundingRule, SignedAmount, Unsupported,
    VoucherId, money_ops::percent_of,
};
use ledgerly_model::{BaseVoucherKind, BillRefKind, Books, LedgerLine, Voucher};
use ledgerly_tds::{
    AdvanceCover, DeductionStatus, EarlierCredit, OpenAdvance, PaidBack, TdsInput, TdsNature,
    TdsWorking,
};

use super::advance::{
    ADVANCE_TDS_KEY, advance_amount, stored_advance_gst, stored_advance_tds, voucher_name,
};
use super::refund::{ask, is_refund, said_of};
use super::several::{caught_up, deduct, deducted_on};
use super::{TdsShape, counts, earlier_credits, shift_party, voucher_ref};
use crate::command::Command;
use crate::error::ApiError;
use crate::tds::masters::TdsLedgerRole;

/// An advance reference on a payment: one `Advance` allocation on the party's line.
pub(super) struct Advance {
    pub voucher: VoucherId,
    pub label: String,
    pub date: Date,
    pub nature: TdsNature,
    pub name: String,
    /// The sum tax was worked on: what was paid less `gst`.
    pub amount: Paise,
    /// The GST in what was paid that the agreement shows separately.
    pub gst: Paise,
}

/// An allocation `Against` an advance reference on a credit to the party.
pub(super) struct Use {
    pub voucher: VoucherId,
    pub date: Date,
    pub name: String,
    pub amount: Paise,
    /// The party paid this part back (a receipt), so no bill used it.
    pub refund: bool,
}

/// What the sums of the year look like once the advances are in them.
pub(super) struct CreditBook {
    /// The year's earlier sums, each counted once.
    pub earlier: Vec<EarlierCredit>,
    /// The part of the voucher's base that taxed advances covered (their tax is deducted).
    pub taxed_cover: Paise,
    /// What the voucher is set against, for its working.
    pub cover: Vec<AdvanceCover>,
    /// Advances of the party still open that the voucher is not set against.
    pub open: Vec<OpenAdvance>,
    /// The other readings the tax must agree with: without what an advance of an earlier year paid
    /// of a bill and, until the person has said, without what the party paid back, and without both.
    pub alts: Vec<Reading>,
    /// What the person said of the sums the party paid back, when there are any this year.
    pub paid_back: Option<PaidBack>,
    /// The year's advances for goods whose whole sum bills (this one too) have used, so they are
    /// not in `earlier`.
    pub used_up: Vec<String>,
}

/// The reading of a voucher with some sums left out of the year.
pub(super) struct Reading {
    /// Whether what the party paid back is what is left out (else an earlier year's part).
    pub refunds: bool,
    /// The year's earlier sums with the same parts left out.
    pub earlier: Vec<EarlierCredit>,
    /// What the earlier year's advances paid of this bill.
    pub left_out: Paise,
    /// The part of the bill this year's taxed advances covered.
    pub taxed_cover: Paise,
    /// As [`CreditBook::used_up`], in this reading.
    pub used_up: Vec<String>,
    /// For goods, how much of the year's excess was taxed before in this reading, when it is not
    /// the one of the book itself (`goods::other_reading`).
    pub goods: Option<Paise>,
}

impl CreditBook {
    /// A book with no advances in it.
    fn plain(earlier: Vec<EarlierCredit>) -> Self {
        CreditBook {
            earlier,
            taxed_cover: Paise::ZERO,
            cover: Vec::new(),
            open: Vec::new(),
            alts: Vec::new(),
            paid_back: None,
            used_up: Vec::new(),
        }
    }
}

/// What a bill is set against, by the parts of its credit.
struct Own {
    cover: Vec<AdvanceCover>,
    taxed: Paise,
    all: Paise,
    prior: Paise,
    prior_taxed: Paise,
}

fn why(what: String, reason: &str) -> Unsupported {
    Unsupported {
        what,
        reason: reason.to_owned(),
    }
}

fn add(a: Paise, b: Paise) -> Result<Paise, ApiError> {
    Ok(a.checked_add(b).map_err(ledgerly_tds::TdsError::from)?)
}

fn sub(a: Paise, b: Paise) -> Result<Paise, ApiError> {
    Ok(a.checked_sub(b).map_err(ledgerly_tds::TdsError::from)?)
}

/// Every advance reference to `party` on the payments in the books.
pub(super) fn advances_of(
    books: &Books,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    party: LedgerId,
) -> Result<Vec<Advance>, ApiError> {
    let mut out = Vec::new();
    for v in books.vouchers.values().filter(|v| counts(v)) {
        let Some((nature, _)) = advance_amount(books, roles, v, party)? else {
            continue;
        };
        // A payment with GST in its advance has one Advance reference (`gst::without_gst`).
        let gst = stored_advance_gst(v).unwrap_or(Paise::ZERO);
        for line in v.ledger_lines.iter().filter(|l| l.ledger == party) {
            for b in &line.bills {
                if b.kind == BillRefKind::Advance && b.amount.side == DrCr::Dr {
                    out.push(Advance {
                        voucher: v.id,
                        label: voucher_name(v),
                        date: v.date,
                        nature,
                        name: b.name.clone(),
                        amount: sub(b.amount.amount, gst)?,
                        gst,
                    });
                }
            }
        }
    }
    Ok(out)
}

/// The base kind of a voucher.
fn kind_of(books: &Books, v: &Voucher) -> Option<BaseVoucherKind> {
    books.masters.voucher_types.get(&v.type_id).map(|t| t.base)
}

/// What the vouchers do with the advance references: the uses (credits Against a reference by a
/// bill, or by a receipt of what the party paid back) and
/// the vouchers that touch a reference in any other way (not the advance's own allocation).
pub(super) fn uses_of(
    books: &Books,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    current: &Voucher,
    party: LedgerId,
    advances: &[Advance],
) -> (Vec<Use>, BTreeMap<String, Vec<String>>) {
    let names: BTreeSet<&str> = advances.iter().map(|a| a.name.as_str()).collect();
    let mut uses = Vec::new();
    let mut foreign: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let others = books
        .vouchers
        .values()
        .filter(|v| counts(v) && v.id != current.id);
    for v in others.chain(std::iter::once(current)) {
        let bill_like = matches!(
            kind_of(books, v),
            Some(BaseVoucherKind::Purchase | BaseVoucherKind::Journal)
        );
        let refund = is_refund(books, roles, v);
        for line in v.ledger_lines.iter().filter(|l| l.ledger == party) {
            for b in &line.bills {
                if !names.contains(b.name.as_str()) {
                    continue;
                }
                let own = b.kind == BillRefKind::Advance
                    && b.amount.side == DrCr::Dr
                    && advances
                        .iter()
                        .any(|a| a.voucher == v.id && a.name == b.name);
                if own {
                    continue;
                }
                if b.kind == BillRefKind::Against
                    && b.amount.side == DrCr::Cr
                    && (bill_like || refund)
                {
                    uses.push(Use {
                        voucher: v.id,
                        date: v.date,
                        name: b.name.clone(),
                        amount: b.amount.amount,
                        refund,
                    });
                } else {
                    foreign
                        .entry(b.name.clone())
                        .or_default()
                        .push(voucher_name(v));
                }
            }
        }
    }
    (uses, foreign)
}

/// Whether two dates are in one financial year.
fn same_year(a: Date, b: Date) -> Result<bool, ApiError> {
    let first = FinancialYear::containing(a).map_err(ledgerly_tds::TdsError::from)?;
    let second = FinancialYear::containing(b).map_err(ledgerly_tds::TdsError::from)?;
    Ok(first.start == second.start)
}

/// Whether which of `group`, advances with one reference, a voucher used makes no difference: tax
/// was deducted on all (`taxed`), none has GST in it, and they are of one nature and one financial
/// year.
fn alike(group: &[&Advance], taxed: &BTreeMap<VoucherId, bool>) -> Result<bool, ApiError> {
    let Some(first) = group.first() else {
        return Ok(false);
    };
    for a in group {
        if taxed.get(&a.voucher) != Some(&true)
            || !a.gst.is_zero()
            || a.nature != first.nature
            || !same_year(a.date, first.date)?
        {
            return Ok(false);
        }
    }
    Ok(true)
}

/// As [`alike`], reading from the books whether tax was deducted on each.
pub(super) fn alike_taxed(
    books: &Books,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    group: &[&Advance],
    current: &Voucher,
) -> Result<bool, ApiError> {
    alike(
        group,
        &taxed_advances(books, roles, group.iter().copied(), current),
    )
}

/// Whether the bill's credit to the party says what it is set against: it has bill-wise details
/// and they are only `New` and `Against` references (so no `On Account` part is left unsaid).
fn credit_known(current: &Voucher, shape: &TdsShape) -> bool {
    current
        .ledger_lines
        .get(shape.party_index)
        .is_some_and(|l| {
            !l.bills.is_empty()
                && l.bills
                    .iter()
                    .all(|b| b.kind == BillRefKind::New || b.kind == BillRefKind::Against)
        })
}

/// Whether tax was deducted on each advance voucher, as `earlier_credits` reads it.
fn taxed_advances<'a>(
    books: &Books,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    advances: impl Iterator<Item = &'a Advance>,
    current: &Voucher,
) -> BTreeMap<VoucherId, bool> {
    let caught_up = caught_up(
        books
            .vouchers
            .values()
            .filter(|v| counts(v) && v.id != current.id),
    );
    let mut out = BTreeMap::new();
    for a in advances {
        let Some(v) = books.vouchers.get(&a.voucher) else {
            continue;
        };
        let deducted = caught_up.contains(&(voucher_ref(a.voucher), a.nature))
            || deducted_on(v, roles, a.nature, false);
        out.insert(a.voucher, deducted);
    }
    out
}

/// The books around one voucher being worked.
struct Ctx<'a> {
    current: &'a Voucher,
    shape: &'a TdsShape,
    advances: &'a [Advance],
    uses: &'a [Use],
    foreign: &'a BTreeMap<String, Vec<String>>,
    /// Whether tax was deducted on each advance voucher.
    taxed: &'a BTreeMap<VoucherId, bool>,
    /// Whether the bill's credit says what it is set against.
    link_known: bool,
    /// The GST on the bill, when it can be told.
    bill_gst: Option<Paise>,
    /// What the person said of the sums the party paid back; `None` until they have.
    paid_back: Option<PaidBack>,
}

impl Ctx<'_> {
    /// The uses of reference `name` by the vouchers up to the current one (and itself). The order
    /// is that of `earlier_credits`: a voucher counts when it is dated on or before the current
    /// one.
    fn uses_up_to_now<'s>(&'s self, name: &'s str) -> impl Iterator<Item = &'s Use> {
        self.uses.iter().filter(move |u| {
            u.name == name && (u.voucher == self.current.id || u.date <= self.current.date)
        })
    }

    /// What has been set against reference `name`, by bills and by refunds.
    fn used_by(&self, name: &str) -> Result<Paise, ApiError> {
        self.uses_up_to_now(name)
            .try_fold(Paise::ZERO, |total, u| add(total, u.amount))
    }

    /// What bills alone have set against reference `name`.
    fn billed_by(&self, name: &str) -> Result<Paise, ApiError> {
        self.uses_up_to_now(name)
            .filter(|u| !u.refund)
            .try_fold(Paise::ZERO, |total, u| add(total, u.amount))
    }

    /// See [`alike`].
    fn alike(&self, group: &[&Advance]) -> Result<bool, ApiError> {
        alike(group, self.taxed)
    }

    /// How `used` of the advances of reference `name`, the older first, falls on each of them:
    /// the part before `skip` is passed over.
    fn older_first(
        &self,
        name: &str,
        skip: Paise,
        used: Paise,
    ) -> Result<Vec<(&Advance, Paise)>, ApiError> {
        let mut group = self.group(name);
        group.sort_by_key(|a| (a.date, a.voucher));
        let end = add(skip, used)?;
        let mut from = Paise::ZERO;
        let mut out = Vec::new();
        for a in group {
            let to = add(from, a.amount)?;
            let part = sub(to.min(end), from.max(skip))?;
            if !part.is_negative() && !part.is_zero() {
                out.push((a, part));
            }
            from = to;
        }
        Ok(out)
    }

    /// The advances dated on or before the current voucher that carry reference `name`.
    fn group(&self, name: &str) -> Vec<&Advance> {
        self.advances
            .iter()
            .filter(|a| a.name == name && a.date <= self.current.date)
            .collect()
    }

    /// The part of advance `rec` that `used`, set against its reference, takes. Advances with one
    /// reference share it: each its whole amount when it equals them all, the older first when
    /// they are alike, else none (those cases are refused by `shared_reference`).
    fn covered_of(&self, rec: &Advance, used: Paise) -> Result<Paise, ApiError> {
        let group = self.group(&rec.name);
        if group.len() < 2 {
            return Ok(used);
        }
        let mut total = Paise::ZERO;
        for a in &group {
            total = add(total, a.amount)?;
        }
        if used == total {
            return Ok(rec.amount);
        }
        if !self.alike(&group)? {
            return Ok(Paise::ZERO);
        }
        self.older_first(&rec.name, Paise::ZERO, used)?
            .into_iter()
            .filter(|(a, _)| a.voucher == rec.voucher)
            .try_fold(Paise::ZERO, |sum, (_, part)| add(sum, part))
    }

    /// How the current voucher is named in a refusal of tax on it.
    fn what(&self) -> String {
        if self.shape.bank.is_some() {
            format!("TDS on advance {}", self.bill())
        } else {
            format!("TDS on bill {}", self.bill())
        }
    }

    /// The current voucher's own uses. On a bill of several natures (round s110) an advance paid
    /// the part of its own nature, so a use of an advance given for another nature of the bill is
    /// that part's, not this one's.
    fn mine(&self) -> Vec<&Use> {
        self.uses
            .iter()
            .filter(|u| u.voucher == self.current.id && !self.of_another_part(&u.name))
            .collect()
    }

    /// Whether every advance with reference `name` is for one other nature of this bill.
    fn of_another_part(&self, name: &str) -> bool {
        let natures: BTreeSet<TdsNature> = self
            .advances
            .iter()
            .filter(|a| a.name == name)
            .map(|a| a.nature)
            .collect();
        natures.len() == 1
            && natures.iter().all(|n| {
                *n != self.shape.nature && self.shape.parts.iter().any(|(part, _)| part == n)
            })
    }

    fn bill(&self) -> String {
        voucher_name(self.current)
    }

    /// Why the bill's use of reference `name` cannot be told, or `None`.
    fn link_problem(&self, name: &str) -> Result<Option<String>, ApiError> {
        let recs: Vec<&Advance> = self.advances.iter().filter(|a| a.name == name).collect();
        let Some(rec) = recs.first() else {
            return Ok(Some(format!(
                "the reference {name} is not an advance paid by a payment"
            )));
        };
        if recs.len() > 1 && !self.alike(&recs)? {
            return Ok(Some(format!(
                "the reference {name} is on more than one advance"
            )));
        }
        if let Some(others) = self.foreign.get(name) {
            return Ok(Some(format!(
                "the reference {name} is also used by {}",
                others.join(", ")
            )));
        }
        if !rec.gst.is_zero() {
            if self.uses.iter().any(|u| u.name == name && u.refund) {
                return Ok(Some(format!(
                    "part of advance {}, which has GST in it, was paid back, and how much of that \
                     was GST is not known",
                    rec.label
                )));
            }
            if !super::gst::same_share(rec, self.shape, self.bill_gst)? {
                return Ok(Some(format!(
                    "advance {} has GST in it, and this bill's GST is not in the same proportion, \
                     so how much of the bill the advance paid is not known",
                    rec.label
                )));
            }
        }
        if rec.nature != self.shape.nature {
            return Ok(Some(format!(
                "advance {} is for another nature of payment",
                rec.label
            )));
        }
        if let Some(late) = recs.iter().find(|a| a.date > self.current.date) {
            return Ok(Some(format!(
                "advance {} is dated after the bill",
                late.label
            )));
        }
        let paid = recs.iter().try_fold(Paise::ZERO, |t, a| add(t, a.amount))?;
        // Every use counts, a later-dated one too: it was saved when that part was still open.
        let used = self
            .uses
            .iter()
            .filter(|u| u.name == name)
            .try_fold(Paise::ZERO, |t, u| add(t, u.amount))?;
        if used > paid {
            let labels: Vec<&str> = recs.iter().map(|a| a.label.as_str()).collect();
            return Ok(Some(format!(
                "more is set against advance {} than it paid",
                labels.join(", ")
            )));
        }
        Ok(None)
    }

    /// The refusal for a reference two advances carry that bills have been set against, when
    /// which advance a bill used cannot be told and matters: the two advances differ in whether
    /// tax was deducted, or only part of it is used and they are not [`alike`]. Two advances whose
    /// reference nothing uses are not refused.
    fn shared_reference(&self) -> Result<Option<Unsupported>, ApiError> {
        let names: BTreeSet<&str> = self.advances.iter().map(|a| a.name.as_str()).collect();
        for name in names {
            let group = self.group(name);
            let used = self.used_by(name)?;
            if group.len() < 2 || used.is_zero() {
                continue;
            }
            let mut total = Paise::ZERO;
            for a in &group {
                total = add(total, a.amount)?;
            }
            let flags: BTreeSet<bool> = group
                .iter()
                .map(|a| self.taxed.get(&a.voucher) == Some(&true))
                .collect();
            let refunded = self.uses_up_to_now(name).any(|u| u.refund);
            let settled = if used == total && !refunded {
                flags.len() == 1 && group.iter().all(|a| a.gst.is_zero())
            } else {
                used <= total && self.alike(&group)?
            };
            if !settled {
                let labels: Vec<&str> = group.iter().map(|a| a.label.as_str()).collect();
                return Ok(Some(why(
                    format!(
                        "{} while advances {} share the reference {name}",
                        self.what(),
                        labels.join(", ")
                    ),
                    "Two advances carry the same reference and bills are set against it, so \
                     which advance a bill used cannot be told. Take the reference off those \
                     bills, give each advance its own, then set the bills against them again.",
                )));
            }
        }
        Ok(None)
    }

    /// The advances of the party and nature that are still open and that the bill is not set
    /// against: they stay sums of their own when the credit says it is not set against them,
    /// and the bill is refused when it does not say.
    fn untied_advance(&self) -> Result<Outcome<Vec<OpenAdvance>>, ApiError> {
        let mine = self.mine();
        let mut open_list = Vec::new();
        for rec in self
            .advances
            .iter()
            .filter(|a| a.nature == self.shape.nature && a.date <= self.current.date)
        {
            let used = self.used_by(&rec.name)?;
            let open = sub(rec.amount, self.covered_of(rec, used)?)?;
            let still_open = !open.is_zero() && !open.is_negative();
            if !still_open || mine.iter().any(|u| u.name == rec.name) {
                continue;
            }
            if !self.link_known {
                return Ok(Outcome::Unsupported(why(
                    format!(
                        "TDS on bill {} while advance {} is open",
                        self.bill(),
                        rec.label
                    ),
                    "Nothing shows whether this bill is set against the advance: the party's \
                     credit on it has no bill references, or holds an On Account part. Set the \
                     bill against the advance (Agst Ref) if it is, or give the credit New or \
                     Against references only if it is not.",
                )));
            }
            open_list.push(OpenAdvance {
                voucher: voucher_ref(rec.voucher),
                name: rec.name.clone(),
                amount: open,
            });
        }
        Ok(Outcome::Value(open_list))
    }

    /// The refusal for a reference the bill is set against whose link cannot be told.
    fn untold_link(&self) -> Result<Option<Unsupported>, ApiError> {
        let mine = self.mine();
        let names: BTreeSet<&str> = mine.iter().map(|u| u.name.as_str()).collect();
        for name in names {
            if let Some(problem) = self.link_problem(name)? {
                return Ok(Some(why(
                    format!("TDS on bill {} set against advance {name}", self.bill()),
                    &format!(
                        "Cannot tell how the bill uses the advance: {problem}. Put that right, or \
                         give the bill a New reference if it is not set against this advance."
                    ),
                )));
            }
        }
        Ok(None)
    }

    /// Counts each advance once among `earlier`: what no bill has used. With `drop_refunds`, what
    /// the party paid back is taken out too (a second reading of `settle`).
    fn count_once(
        &self,
        earlier: &mut Vec<EarlierCredit>,
        drop_refunds: bool,
    ) -> Result<Outcome<()>, ApiError> {
        let ids: BTreeSet<VoucherId> = self
            .advances
            .iter()
            .filter(|a| a.nature == self.shape.nature)
            .map(|a| a.voucher)
            .collect();
        for id in ids {
            let key = voucher_ref(id);
            let Some(at) = earlier
                .iter()
                .position(|e| e.id == key && e.nature == self.shape.nature)
            else {
                continue;
            };
            let mut covered = Paise::ZERO;
            for rec in self.advances.iter().filter(|a| a.voucher == id) {
                let used = if drop_refunds {
                    self.used_by(&rec.name)?
                } else {
                    self.billed_by(&rec.name)?
                };
                covered = add(covered, self.covered_of(rec, used)?)?;
            }
            let Some(entry) = earlier.get_mut(at) else {
                continue;
            };
            let rest = sub(entry.amount, covered)?;
            if rest.is_negative() {
                return Ok(Outcome::unsupported(
                    format!("TDS on advance {}", voucher_name_of(self.advances, id)),
                    "More is set against the advance than it paid. Correct the amounts.",
                ));
            }
            entry.amount = rest;
        }
        earlier.retain(|e| !e.amount.is_zero());
        Ok(Outcome::Value(()))
    }

    /// Splits the part of an earlier bill that a taxed advance paid off the bill's sum: it is a
    /// deducted sum of its own. With `drop_prior`, the part an advance of an earlier financial
    /// year paid is taken out of the year altogether (the second reading of `settle`).
    fn split_bills(
        &self,
        earlier: &mut Vec<EarlierCredit>,
        drop_prior: bool,
    ) -> Result<Option<Unsupported>, ApiError> {
        // Per bill: the part to split off as deducted, and the part to leave out.
        let mut parts: BTreeMap<VoucherId, (Paise, Paise)> = BTreeMap::new();
        for u in self
            .uses
            .iter()
            .filter(|u| !u.refund && u.voucher != self.current.id && u.date <= self.current.date)
        {
            // An advance pays the part of its own nature of a bill.
            let Some(rec) = self
                .advances
                .iter()
                .find(|a| a.name == u.name && a.nature == self.shape.nature)
            else {
                continue;
            };
            let prior = !same_year(rec.date, u.date)?;
            let part = parts.entry(u.voucher).or_insert((Paise::ZERO, Paise::ZERO));
            if drop_prior && prior {
                part.1 = add(part.1, u.amount)?;
            } else if self.shape.nature != TdsNature::PurchaseOfGoods
                && self.taxed.get(&rec.voucher) == Some(&true)
            {
                // Goods are taxed on the year's excess, not by the bill, so theirs stay whole.
                part.0 = add(part.0, u.amount)?;
            }
        }
        let mut split_off = Vec::new();
        for (id, (split, left_out)) in parts {
            let key = voucher_ref(id);
            let Some(entry) = earlier
                .iter_mut()
                .find(|e| e.id == key && e.nature == self.shape.nature)
            else {
                continue;
            };
            let rest = sub(sub(entry.amount, split)?, left_out)?;
            if rest.is_negative() {
                return Ok(Some(why(
                    format!("TDS on bill {key} set against an advance"),
                    "More is set against an advance than the bill's amount before GST. Correct \
                     the amounts.",
                )));
            }
            entry.amount = rest;
            if !split.is_zero() {
                split_off.push(EarlierCredit {
                    id: key,
                    date: entry.date,
                    nature: self.shape.nature,
                    amount: split,
                    tds_deducted: true,
                });
            }
        }
        earlier.retain(|e| !e.amount.is_zero());
        earlier.extend(split_off);
        Ok(None)
    }

    /// Whether any voucher up to the current one is set against an advance of an earlier
    /// financial year than its own.
    fn prior_uses(&self) -> Result<bool, ApiError> {
        for u in self
            .uses
            .iter()
            .filter(|u| !u.refund && (u.voucher == self.current.id || u.date <= self.current.date))
        {
            if let Some(rec) = self.advances.iter().find(|a| a.name == u.name)
                && !same_year(rec.date, u.date)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// What the current voucher is set against, the part of its base taxed advances covered, the
    /// part all advances covered, and how much of each came from an earlier financial year.
    fn own_cover(&self) -> Result<Own, ApiError> {
        let mut own = Own {
            cover: Vec::new(),
            taxed: Paise::ZERO,
            all: Paise::ZERO,
            prior: Paise::ZERO,
            prior_taxed: Paise::ZERO,
        };
        let mut before: BTreeMap<&str, Paise> = BTreeMap::new();
        for u in self.mine() {
            let Some(rec) = self.advances.iter().find(|a| a.name == u.name) else {
                continue;
            };
            let was_taxed = self.taxed.get(&rec.voucher) == Some(&true);
            let prior = !same_year(rec.date, self.current.date)?;
            own.all = add(own.all, u.amount)?;
            if was_taxed {
                own.taxed = add(own.taxed, u.amount)?;
            }
            if prior {
                own.prior = add(own.prior, u.amount)?;
                if was_taxed {
                    own.prior_taxed = add(own.prior_taxed, u.amount)?;
                }
            }
            // Advances sharing the reference: this bill takes what the other vouchers left, the
            // older advance first.
            let skip = match before.get(u.name.as_str()) {
                Some(p) => *p,
                None => self
                    .uses_up_to_now(&u.name)
                    .filter(|o| o.voucher != self.current.id)
                    .try_fold(Paise::ZERO, |t, o| add(t, o.amount))?,
            };
            before.insert(&u.name, add(skip, u.amount)?);
            let parts = if self.group(&u.name).len() > 1 {
                self.older_first(&u.name, skip, u.amount)?
            } else {
                vec![(rec, u.amount)]
            };
            for (advance, amount) in parts {
                own.cover.push(AdvanceCover {
                    voucher: voucher_ref(advance.voucher),
                    name: u.name.clone(),
                    amount,
                    taxed: was_taxed,
                });
            }
        }
        Ok(own)
    }

    /// Whether the party paid back, up to the current voucher, part of an advance of this nature and
    /// of the current voucher's year: only then can the sums of the year turn on it.
    fn refunds(&self) -> Result<bool, ApiError> {
        for u in self
            .uses
            .iter()
            .filter(|u| u.refund && u.date <= self.current.date)
        {
            for a in self.advances {
                if a.name == u.name
                    && a.nature == self.shape.nature
                    && same_year(a.date, self.current.date)?
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// The year's advances for goods that are not in `earlier`, their whole sum used by bills or
    /// left out: the tax taken on them still counts.
    fn used_up(&self, earlier: &[EarlierCredit]) -> Result<Vec<String>, ApiError> {
        let mut out = Vec::new();
        for a in self.advances {
            let id = voucher_ref(a.voucher);
            if a.nature == TdsNature::PurchaseOfGoods
                && self.shape.nature == a.nature
                && a.voucher != self.current.id
                && a.date <= self.current.date
                && same_year(a.date, self.current.date)?
                && !earlier.iter().any(|e| e.id == id)
                && !out.contains(&id)
            {
                out.push(id);
            }
        }
        Ok(out)
    }

    /// The sums of the year with every advance counted once, and what the voucher is set
    /// against; see [`credit_book`].
    fn book(&self, mut earlier: Vec<EarlierCredit>) -> Result<Outcome<CreditBook>, ApiError> {
        let is_bill = self.shape.bank.is_none();
        let mut open = Vec::new();
        // An advance counts the others' sums too, so what bills used of them must be known.
        if let Some(u) = self.shared_reference()? {
            return Ok(Outcome::Unsupported(u));
        }
        if is_bill {
            match self.untied_advance()? {
                Outcome::Value(list) => open = list,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            }
            if let Some(u) = self.untold_link()? {
                return Ok(Outcome::Unsupported(u));
            }
        }
        let as_read = earlier.clone();
        let refunds = self.refunds()?;
        let paid_back = self.paid_back.filter(|_| refunds);
        let left_out = paid_back == Some(PaidBack::LeftOut);
        if let Outcome::Unsupported(u) = self.count_once(&mut earlier, left_out)? {
            return Ok(Outcome::Unsupported(u));
        }
        if let Some(u) = self.split_bills(&mut earlier, false)? {
            return Ok(Outcome::Unsupported(u));
        }
        let own = self.own_cover()?;
        if is_bill && own.all > self.shape.base {
            return Ok(Outcome::unsupported(
                format!("TDS on bill {} set against advances", self.bill()),
                "More is set against the advances than the bill's amount before GST. Set the \
                 bill against the part of the advances that belongs to it.",
            ));
        }
        let used_up = self.used_up(&earlier)?;
        let prior = is_bill && self.prior_uses()?;
        let mut alts = Vec::new();
        for (drop_prior, other_refunds) in [(true, false), (false, true), (true, true)] {
            // What the person said of the sums paid back leaves no other reading of them.
            if (drop_prior && !prior) || (other_refunds && (!refunds || paid_back.is_some())) {
                continue;
            }
            let mut again = as_read.clone();
            let drop_refunds = left_out || other_refunds;
            if let Outcome::Unsupported(u) = self.count_once(&mut again, drop_refunds)? {
                return Ok(Outcome::Unsupported(u));
            }
            if let Some(u) = self.split_bills(&mut again, drop_prior)? {
                return Ok(Outcome::Unsupported(u));
            }
            alts.push(Reading {
                refunds: other_refunds,
                used_up: self.used_up(&again)?,
                goods: None,
                earlier: again,
                left_out: if drop_prior { own.prior } else { Paise::ZERO },
                taxed_cover: if drop_prior {
                    sub(own.taxed, own.prior_taxed)?
                } else {
                    own.taxed
                },
            });
        }
        Ok(Outcome::Value(CreditBook {
            earlier,
            taxed_cover: own.taxed,
            cover: own.cover,
            open,
            alts,
            paid_back,
            used_up,
        }))
    }
}

/// How an advance voucher is named in a refusal.
fn voucher_name_of(advances: &[Advance], id: VoucherId) -> String {
    advances
        .iter()
        .find(|a| a.voucher == id)
        .map_or_else(|| voucher_ref(id), |a| a.label.clone())
}

/// The sums of the year for `current` (a bill, or an advance payment when `shape.bank` is set)
/// with every advance counted once, and what `current` is set against. `Unsupported` when the
/// link between a bill and the advances cannot be told.
pub(super) fn credit_book(
    books: &Books,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    current: &Voucher,
    shape: &TdsShape,
) -> Result<Outcome<CreditBook>, ApiError> {
    let earlier = earlier_credits(books, roles, current, shape.party)?;
    let advances = advances_of(books, roles, shape.party)?;
    if advances.is_empty() {
        return Ok(Outcome::Value(CreditBook::plain(earlier)));
    }
    let (mut uses, foreign) = uses_of(books, roles, current, shape.party, &advances);
    super::gst::take_out_gst(&advances, &mut uses)?;
    let taxed = taxed_advances(books, roles, advances.iter(), current);
    let mut ctx = Ctx {
        current,
        shape,
        advances: &advances,
        uses: &uses,
        foreign: &foreign,
        taxed: &taxed,
        link_known: credit_known(current, shape),
        bill_gst: super::gst::gst_on(books, current)?,
        paid_back: None,
    };
    if ctx.refunds()? {
        match said_of(books, current, shape.party)? {
            Outcome::Value(said) => ctx.paid_back = said,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
    }
    ctx.book(earlier)
}

/// Adds `delta` (negative lowers) to a credit line of the party. A line with several bill
/// references (only `New` and `Against`) moves its one `New` reference, the part still to be
/// paid; with none, or with several, it is left as it was and `false` is given.
pub(super) fn shift_credit(line: &mut LedgerLine, delta: Paise) -> Result<bool, ApiError> {
    if line.bills.len() <= 1 {
        return shift_party(line, delta);
    }
    if line
        .bills
        .iter()
        .any(|b| b.kind != BillRefKind::New && b.kind != BillRefKind::Against)
    {
        return Ok(false);
    }
    let news: Vec<usize> = line
        .bills
        .iter()
        .enumerate()
        .filter(|(_, b)| b.kind == BillRefKind::New)
        .map(|(i, _)| i)
        .collect();
    let [at] = news[..] else {
        return Ok(false);
    };
    let side = line.amount.side;
    let new_line = add(line.amount.amount, delta)?;
    let Some(bill) = line.bills.get_mut(at) else {
        return Ok(false);
    };
    let new_bill = add(bill.amount.amount, delta)?;
    if new_line.is_negative() || new_bill.is_negative() || bill.amount.side != side {
        return Ok(false);
    }
    bill.amount.amount = new_bill;
    line.amount.amount = new_line;
    Ok(true)
}

/// As [`shift_credit`] on a bill's party line, and past nil where the tax is more than the bill:
/// the party is then debited with the rest, or a line so debited is credited again when the tax
/// is taken back out.
///
/// The Acts put the tax "on the entire amount of such income or sum, where the ... aggregate of
/// amounts exceeds the threshold limit" at the credit that crosses it (2025 s.393(1)(a) and (c),
/// Gazette print read 2026-12-21 on ICAI's site), so a small bill can carry more tax than its
/// own amount. The deductor pays it for the party, who owes what the bill did not cover.
/// `false`, with the line as it was, when a line that would change sides has bill references
/// other than one `New` for the whole line.
pub(super) fn move_credit(line: &mut LedgerLine, delta: Paise) -> Result<bool, ApiError> {
    let was = match line.amount.side {
        DrCr::Cr => line.amount.amount,
        DrCr::Dr => sub(Paise::ZERO, line.amount.amount)?,
    };
    let now = add(was, delta)?;
    if line.amount.side == DrCr::Cr && !now.is_negative() {
        return shift_credit(line, delta);
    }
    let amount = if now.is_negative() {
        SignedAmount::dr(sub(Paise::ZERO, now)?)
    } else {
        SignedAmount::cr(now)
    };
    match line.bills.len() {
        0 => {}
        1 => {
            let before = line.amount;
            let Some(bill) = line.bills.first_mut() else {
                return Ok(false);
            };
            if bill.kind != BillRefKind::New || bill.amount != before {
                return Ok(false);
            }
            bill.amount = amount;
        }
        _ => return Ok(false),
    }
    line.amount = amount;
    Ok(true)
}

/// `working` for a voucher set against advances: the parts they cover are kept with it, and
/// where tax is deducted the part a taxed advance covered is left out of the base (its tax was
/// deducted at the advance, at the rate of that date). The threshold tests were made on the whole
/// sum.
fn net_of_cover(
    mut working: TdsWorking,
    base: Paise,
    taxed: Paise,
    cover: Vec<AdvanceCover>,
) -> Result<TdsWorking, ApiError> {
    working.advance_cover = cover;
    if taxed.is_zero() || working.status != DeductionStatus::Deducted {
        return Ok(working);
    }
    let net = sub(base, taxed)?;
    working.base = net;
    if working.nature == TdsNature::PurchaseOfGoods {
        // Its tax is on the year's excess, which counts the advance once and leaves out the part
        // it was taxed on.
        return Ok(working);
    }
    working.tax_on_bill = percent_of(net, working.rate, RoundingRule::HalfUpToPaise)
        .map_err(ledgerly_tds::TdsError::from)?;
    let mut total = working.tax_on_bill;
    for c in &working.catch_up {
        total = add(total, c.tax)?;
    }
    working.total_tax = total;
    Ok(working)
}

/// The working of a bill (or advance) once the advances are in it: the parts they cover and the
/// open advances are kept with it, and tax is worked on what a taxed advance did not cover.
/// `worked` is the engine's working on `input` as it stands.
///
/// A bill that an advance of an earlier financial year covers part of is worked again with that
/// part left out of this year, and refused when the tax differs: the sources read do not say
/// whether such a part counts towards the new year's limits. The same is done with what the party
/// paid back of an advance, until the person has said whether it counts.
pub(super) fn settle(
    voucher: &Voucher,
    input: &TdsInput,
    worked: TdsWorking,
    book: CreditBook,
    goods: Option<Paise>,
) -> Result<Outcome<TdsWorking>, ApiError> {
    let base = input.amount;
    let mut working = net_of_cover(worked, base, book.taxed_cover, book.cover)?;
    working.open_advances = book.open;
    working.paid_back = book.paid_back;
    if working.nature == TdsNature::PurchaseOfGoods
        && working.taxed.is_some_and(|t| t > working.base)
        && !working.advance_cover.is_empty()
    {
        return Ok(Outcome::Unsupported(why(
            format!(
                "TDS on bill {} set against an advance for goods",
                voucher_name(voucher)
            ),
            "More of the year's excess over Rs 50 lakh is untaxed than the part of this bill the \
             advance did not pay, so some of it was due on an earlier bill or advance. Alter and \
             save the earlier ones, oldest first, then enter this bill.",
        )));
    }
    if working.status == DeductionStatus::Transporter {
        // No tax, whichever year an advance set against the bill is counted in.
        return Ok(Outcome::Value(working));
    }
    for alt in book.alts {
        let left = sub(base, alt.left_out)?;
        let other = if left.is_zero() {
            Paise::ZERO
        } else {
            let mut again = input.clone();
            again.amount = left;
            again.earlier = alt.earlier;
            match deduct(&again, alt.goods.or(goods))? {
                Outcome::Value(w) => net_of_cover(w, left, alt.taxed_cover, Vec::new())?.total_tax,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            }
        };
        if other != working.total_tax {
            return Ok(Outcome::Unsupported(if alt.refunds {
                ask(voucher, Some((working.total_tax, other)))
            } else {
                differs(voucher)
            }));
        }
    }
    Ok(Outcome::Value(working))
}

/// The refusal of a bill whose tax depends on whether what an advance of an earlier year paid counts
/// towards this year's limits.
fn differs(voucher: &Voucher) -> Unsupported {
    why(
        format!(
            "TDS on bill {} set against an advance of an earlier year",
            voucher_name(voucher)
        ),
        "Whether the part of the bill that an advance of the earlier financial year paid \
         counts towards this year's limits is not settled, and the tax comes out differently \
         counted and left out, so the bill cannot be saved.",
    )
}

/// The vouchers, each named with its kind, that are set against a reference `advance` holds:
/// another voucher that credits
/// the same party `Against` the name. Empty when `advance` carries no answers about tax on an
/// advance (it is not one this round worked) or nothing uses it.
pub(super) fn bills_using(books: &Books, advance: &Voucher) -> Vec<String> {
    if stored_advance_tds(advance).is_none() {
        return Vec::new();
    }
    let mut refs: BTreeSet<(LedgerId, &str)> = BTreeSet::new();
    for line in &advance.ledger_lines {
        for b in &line.bills {
            if b.kind == BillRefKind::Advance && b.amount.side == DrCr::Dr {
                refs.insert((line.ledger, b.name.as_str()));
            }
        }
    }
    books
        .vouchers
        .values()
        .filter(|v| counts(v) && v.id != advance.id)
        .filter(|v| {
            v.ledger_lines.iter().any(|l| {
                l.bills.iter().any(|b| {
                    b.kind == BillRefKind::Against
                        && b.amount.side == DrCr::Cr
                        && refs.contains(&(l.ledger, b.name.as_str()))
                })
            })
        })
        .map(|v| {
            let kind = if kind_of(books, v) == Some(BaseVoucherKind::Receipt) {
                "receipt"
            } else {
                "bill"
            };
            format!("{kind} {}", voucher_name(v))
        })
        .collect()
}

/// Whether `altered` pays the same advance as `stored`: the type, the date, the answers about its
/// tax and every line's ledger, amount and bill references are unchanged (a narration or a bank
/// detail may differ).
fn same_advance(stored: &Voucher, altered: &Voucher) -> bool {
    let answers = |v: &Voucher| v.rare.extra.get(ADVANCE_TDS_KEY).cloned();
    stored.type_id == altered.type_id
        && stored.date == altered.date
        && stored.status == altered.status
        && answers(stored) == answers(altered)
        && stored.ledger_lines.len() == altered.ledger_lines.len()
        && stored
            .ledger_lines
            .iter()
            .zip(altered.ledger_lines.iter())
            .all(|(was, now)| {
                was.ledger == now.ledger && was.amount == now.amount && was.bills == now.bills
            })
}

/// The sentence that says why advance `advance` cannot be cancelled, deleted or altered while
/// `users` are set against it.
pub(super) fn advance_in_use_reason(advance: &Voucher, users: &[String]) -> String {
    format!(
        "advance {} is set against by {}; the tax on that part was worked with the advance, so \
         a bill would be left untaxed or taxed twice, and a receipt would return nothing. Alter \
         or cancel what is set against it first",
        voucher_name(advance),
        users.join(", ")
    )
}

/// The refusal for cancelling, deleting or altering an advance payment that a bill is set
/// against, naming the bill; `None` for any other command or an advance no bill uses.
pub(crate) fn advance_in_use_guard(cmd: &Command, books: &Books) -> Option<Unsupported> {
    let (id, what) = if let Command::CancelVoucher(id) = cmd {
        (*id, "cancelling an advance that a bill is set against")
    } else if let Command::DeleteVoucher(id) | Command::DeleteVoucherKeepingNumbers(id) = cmd {
        (*id, "deleting an advance that a bill is set against")
    } else if let Command::AlterVoucher(v) = cmd {
        (v.id, "altering an advance that a bill is set against")
    } else {
        return None;
    };
    let stored = books.vouchers.get(&id)?;
    if let Command::AlterVoucher(v) = cmd
        && same_advance(stored, v)
    {
        return None;
    }
    let users = bills_using(books, stored);
    (!users.is_empty()).then(|| why(what.to_owned(), &advance_in_use_reason(stored, &users)))
}
