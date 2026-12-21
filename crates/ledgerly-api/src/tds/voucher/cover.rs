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
//! advance); a reference carried by two advances, or by another voucher (a refund, a payment of
//! the reference, a merged `New` reference); an advance of another nature, another financial
//! year, or dated after the bill; more set against an advance than it paid; more set against
//! the bill than its amount before GST.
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
    AdvanceCover, DeductionStatus, EarlierCredit, OpenAdvance, TdsInput, TdsNature, TdsWorking,
};

use super::advance::{ADVANCE_TDS_KEY, advance_amount, stored_advance_tds, voucher_name};
use super::several::{caught_up, deduct, deducted_on};
use super::{TdsShape, counts, earlier_credits, shift_party, voucher_ref};
use crate::command::Command;
use crate::error::ApiError;
use crate::facade::Api;
use crate::tds::masters::TdsLedgerRole;

/// An advance reference on a payment: one `Advance` allocation on the party's line.
struct Advance {
    voucher: VoucherId,
    label: String,
    date: Date,
    nature: TdsNature,
    name: String,
    amount: Paise,
}

/// An allocation `Against` an advance reference on a credit to the party.
struct Use {
    voucher: VoucherId,
    date: Date,
    name: String,
    amount: Paise,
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
    /// The second reading of a bill that an advance of an earlier year covers part of.
    pub alt: Option<Reading>,
}

/// The reading of a bill with what an earlier year's advance paid left out of this year.
pub(super) struct Reading {
    /// The year's earlier sums with the same parts left out.
    pub earlier: Vec<EarlierCredit>,
    /// What the earlier year's advances paid of this bill.
    pub left_out: Paise,
    /// The part of the bill this year's taxed advances covered.
    pub taxed_cover: Paise,
}

impl CreditBook {
    /// A book with no advances in it.
    fn plain(earlier: Vec<EarlierCredit>) -> Self {
        CreditBook {
            earlier,
            taxed_cover: Paise::ZERO,
            cover: Vec::new(),
            open: Vec::new(),
            alt: None,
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
fn advances_of(
    books: &Books,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    party: LedgerId,
) -> Result<Vec<Advance>, ApiError> {
    let mut out = Vec::new();
    for v in books.vouchers.values().filter(|v| counts(v)) {
        let Some((nature, _)) = advance_amount(books, roles, v, party)? else {
            continue;
        };
        for line in v.ledger_lines.iter().filter(|l| l.ledger == party) {
            for b in &line.bills {
                if b.kind == BillRefKind::Advance && b.amount.side == DrCr::Dr {
                    out.push(Advance {
                        voucher: v.id,
                        label: voucher_name(v),
                        date: v.date,
                        nature,
                        name: b.name.clone(),
                        amount: b.amount.amount,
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

/// What the vouchers do with the advance references: the uses (credits Against a reference) and
/// the vouchers that touch a reference in any other way (not the advance's own allocation).
fn uses_of(
    books: &Books,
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
                if b.kind == BillRefKind::Against && b.amount.side == DrCr::Cr && bill_like {
                    uses.push(Use {
                        voucher: v.id,
                        date: v.date,
                        name: b.name.clone(),
                        amount: b.amount.amount,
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
fn taxed_advances(
    books: &Books,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    advances: &[Advance],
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
}

impl Ctx<'_> {
    /// What the vouchers up to the current one (and itself) have set against reference `name`.
    /// The order is that of `earlier_credits`: a voucher counts when it is dated on or before
    /// the current one.
    fn used_by(&self, name: &str) -> Result<Paise, ApiError> {
        let mut total = Paise::ZERO;
        for u in self.uses.iter().filter(|u| {
            u.name == name && (u.voucher == self.current.id || u.date <= self.current.date)
        }) {
            total = add(total, u.amount)?;
        }
        Ok(total)
    }

    /// The advances dated on or before the current voucher that carry reference `name`.
    fn group(&self, name: &str) -> Vec<&Advance> {
        self.advances
            .iter()
            .filter(|a| a.name == name && a.date <= self.current.date)
            .collect()
    }

    /// What has been set against advance `rec`. Two advances with one reference share what was
    /// set against it: all of it when it equals both, else none is placed on either (the cases
    /// between are refused by `shared_reference`).
    fn covered_of(&self, rec: &Advance) -> Result<Paise, ApiError> {
        let used = self.used_by(&rec.name)?;
        let group = self.group(&rec.name);
        if group.len() < 2 {
            return Ok(used);
        }
        let mut total = Paise::ZERO;
        for a in &group {
            total = add(total, a.amount)?;
        }
        Ok(if used == total {
            rec.amount
        } else {
            Paise::ZERO
        })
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
        let [rec] = recs[..] else {
            return Ok(Some(if recs.is_empty() {
                format!("the reference {name} is not an advance paid by a payment")
            } else {
                format!("the reference {name} is on more than one advance")
            }));
        };
        if let Some(others) = self.foreign.get(name) {
            return Ok(Some(format!(
                "the reference {name} is also used by {}",
                others.join(", ")
            )));
        }
        if rec.nature != self.shape.nature {
            return Ok(Some(format!(
                "advance {} is for another nature of payment",
                rec.label
            )));
        }
        if rec.date > self.current.date {
            return Ok(Some(format!(
                "advance {} is dated after the bill",
                rec.label
            )));
        }
        if self.used_by(name)? > rec.amount {
            return Ok(Some(format!(
                "more is set against advance {} than it paid",
                rec.label
            )));
        }
        Ok(None)
    }

    /// The refusal for a reference two advances carry that bills have been set against, when
    /// which advance a bill used cannot be told: only part of it is used, or the two advances
    /// differ in whether tax was deducted. A bill that names such a reference is refused by
    /// `untold_link`; two advances whose reference nothing uses are not refused here.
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
            if used != total || flags.len() > 1 {
                let labels: Vec<&str> = group.iter().map(|a| a.label.as_str()).collect();
                return Ok(Some(why(
                    format!(
                        "TDS on bill {} while advances {} share the reference {name}",
                        self.bill(),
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
            let open = sub(rec.amount, self.covered_of(rec)?)?;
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

    /// Counts each advance once among `earlier`: what no voucher has used.
    fn count_once(&self, earlier: &mut Vec<EarlierCredit>) -> Result<Outcome<()>, ApiError> {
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
                covered = add(covered, self.covered_of(rec)?)?;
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
            .filter(|u| u.voucher != self.current.id && u.date <= self.current.date)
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
            } else if self.taxed.get(&rec.voucher) == Some(&true) {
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
            .filter(|u| u.voucher == self.current.id || u.date <= self.current.date)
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
            own.cover.push(AdvanceCover {
                voucher: voucher_ref(rec.voucher),
                name: u.name.clone(),
                amount: u.amount,
                taxed: was_taxed,
            });
        }
        Ok(own)
    }

    /// The sums of the year with every advance counted once, and what the voucher is set
    /// against; see [`credit_book`].
    fn book(&self, mut earlier: Vec<EarlierCredit>) -> Result<Outcome<CreditBook>, ApiError> {
        let is_bill = self.shape.bank.is_none();
        let mut open = Vec::new();
        if is_bill {
            if let Some(u) = self.shared_reference()? {
                return Ok(Outcome::Unsupported(u));
            }
            match self.untied_advance()? {
                Outcome::Value(list) => open = list,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            }
            if let Some(u) = self.untold_link()? {
                return Ok(Outcome::Unsupported(u));
            }
        }
        if let Outcome::Unsupported(u) = self.count_once(&mut earlier)? {
            return Ok(Outcome::Unsupported(u));
        }
        let mut left_out = earlier.clone();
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
        let alt = if is_bill && self.prior_uses()? {
            if let Some(u) = self.split_bills(&mut left_out, true)? {
                return Ok(Outcome::Unsupported(u));
            }
            Some(Reading {
                earlier: left_out,
                left_out: own.prior,
                taxed_cover: sub(own.taxed, own.prior_taxed)?,
            })
        } else {
            None
        };
        Ok(Outcome::Value(CreditBook {
            earlier,
            taxed_cover: own.taxed,
            cover: own.cover,
            open,
            alt,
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
    let (uses, foreign) = uses_of(books, current, shape.party, &advances);
    let taxed = taxed_advances(books, roles, &advances, current);
    let ctx = Ctx {
        current,
        shape,
        advances: &advances,
        uses: &uses,
        foreign: &foreign,
        taxed: &taxed,
        link_known: credit_known(current, shape),
    };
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
/// whether such a part counts towards the new year's limits.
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
    if working.status == DeductionStatus::Transporter {
        // No tax, whichever year an advance set against the bill is counted in.
        return Ok(Outcome::Value(working));
    }
    let Some(alt) = book.alt else {
        return Ok(Outcome::Value(working));
    };
    let left = sub(base, alt.left_out)?;
    let other = if left.is_zero() {
        Paise::ZERO
    } else {
        let mut again = input.clone();
        again.amount = left;
        again.earlier = alt.earlier;
        match deduct(&again, goods)? {
            Outcome::Value(w) => net_of_cover(w, left, alt.taxed_cover, Vec::new())?.total_tax,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
    };
    if other == working.total_tax {
        return Ok(Outcome::Value(working));
    }
    Ok(Outcome::unsupported(
        format!(
            "TDS on bill {} set against an advance of an earlier year",
            voucher_name(voucher)
        ),
        "Whether the part of the bill that an advance of the earlier financial year paid counts \
         towards this year's limits is not settled, and the tax comes out differently counted \
         and left out, so the bill cannot be saved.",
    ))
}

/// The vouchers that are set against a reference `advance` holds: another voucher that credits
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
        .map(voucher_name)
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
        "advance {} is set against by {}; the tax on that part of the bill was worked with the \
         advance, so the bill would be left untaxed or taxed twice. Alter or cancel the bill \
         first",
        voucher_name(advance),
        users
            .iter()
            .map(|n| format!("bill {n}"))
            .collect::<Vec<_>>()
            .join(", ")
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

impl Api {
    /// The refusal for a voucher with no nature-of-payment line that credits the party Against
    /// an advance reference TDS was worked on (a refund of the advance, for example): the tax
    /// deducted on the advance would be left as it was. `None` when there is none.
    pub(super) fn against_advance_refusal(
        &self,
        voucher: &Voucher,
        roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    ) -> Result<Option<Unsupported>, ApiError> {
        let credits_party = |l: &LedgerLine| {
            l.amount.side == DrCr::Cr
                && matches!(roles.get(&l.ledger), Some(TdsLedgerRole::Deductee { .. }))
                && l.bills.iter().any(|b| b.kind == BillRefKind::Against)
        };
        if !voucher.ledger_lines.iter().any(credits_party) {
            return Ok(None);
        }
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Some(u)),
        };
        for line in voucher.ledger_lines.iter().filter(|l| credits_party(l)) {
            let advances = advances_of(&books, roles, line.ledger)?;
            for b in line.bills.iter().filter(|b| b.kind == BillRefKind::Against) {
                if advances
                    .iter()
                    .any(|a| a.name == b.name && a.voucher != voucher.id)
                {
                    return Ok(Some(why(
                        format!(
                            "TDS on {} set against advance {}",
                            voucher_name(voucher),
                            b.name
                        ),
                        "A voucher with no nature of payment set against an advance (a refund, \
                         for example) is not worked out: tax may have been deducted on the \
                         advance, and this voucher would leave it as it was, so it cannot be saved.",
                    )));
                }
            }
        }
        Ok(None)
    }
}
