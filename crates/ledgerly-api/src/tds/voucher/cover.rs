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

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{
    Date, DrCr, FinancialYear, LedgerId, Outcome, Paise, RoundingRule, Unsupported, VoucherId,
    money_ops::percent_of,
};
use ledgerly_model::{BaseVoucherKind, BillRefKind, Books, LedgerLine, Voucher};
use ledgerly_tds::{AdvanceCover, DeductionStatus, EarlierCredit, TdsNature, TdsWorking};

use super::advance::{advance_amount, voucher_name};
use super::{TdsShape, counts, earlier_credits, shift_party, voucher_ref};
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

/// The books around one voucher being worked.
struct Ctx<'a> {
    current: &'a Voucher,
    shape: &'a TdsShape,
    advances: &'a [Advance],
    uses: &'a [Use],
    foreign: &'a BTreeMap<String, Vec<String>>,
}

impl Ctx<'_> {
    /// What the vouchers up to the current one (and itself) have set against reference `name`.
    fn used_by(&self, name: &str) -> Result<Paise, ApiError> {
        let mut total = Paise::ZERO;
        for u in self.uses.iter().filter(|u| {
            u.name == name && (u.voucher == self.current.id || u.date <= self.current.date)
        }) {
            total = add(total, u.amount)?;
        }
        Ok(total)
    }

    /// The current voucher's own uses.
    fn mine(&self) -> Vec<&Use> {
        self.uses
            .iter()
            .filter(|u| u.voucher == self.current.id)
            .collect()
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
        if !same_year(rec.date, self.current.date)? {
            return Ok(Some(format!(
                "advance {} is in another financial year than the bill",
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

    /// The refusal for a bill beside an advance of its party and nature that is still open and
    /// that nothing ties the bill to, or for a reference two advances carry.
    fn untied_advance(&self) -> Result<Option<Unsupported>, ApiError> {
        let mine = self.mine();
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for rec in self
            .advances
            .iter()
            .filter(|a| a.nature == self.shape.nature && a.date <= self.current.date)
        {
            let duplicate = !seen.insert(rec.name.as_str());
            let open = sub(rec.amount, self.used_by(&rec.name)?)?;
            let still_open = !open.is_zero() && !open.is_negative();
            let linked = mine.iter().any(|u| u.name == rec.name);
            let what = format!(
                "TDS on bill {} while advance {} is open",
                self.bill(),
                rec.label
            );
            if duplicate {
                return Ok(Some(why(
                    what,
                    "Two advances carry the same reference, so a bill cannot be set against one \
                     of them. Give each advance its own reference.",
                )));
            }
            if still_open && !linked {
                return Ok(Some(why(
                    what,
                    "Tax was already deducted on the advance, and nothing ties this bill to it. \
                     Set the bill against the advance (Agst Ref), or deduct by hand.",
                )));
            }
        }
        Ok(None)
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
                        "Cannot tell how the bill uses the advance: {problem}. Deduct by hand."
                    ),
                )));
            }
        }
        Ok(None)
    }

    /// Counts each advance once among `earlier`: what no voucher has used. Gives, per advance
    /// voucher, whether tax was deducted on it.
    fn count_once(
        &self,
        earlier: &mut Vec<EarlierCredit>,
    ) -> Result<Outcome<BTreeMap<VoucherId, bool>>, ApiError> {
        let mut taxed = BTreeMap::new();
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
                covered = add(covered, self.used_by(&rec.name)?)?;
            }
            let Some(entry) = earlier.get_mut(at) else {
                continue;
            };
            taxed.insert(id, entry.tds_deducted);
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
        Ok(Outcome::Value(taxed))
    }

    /// Splits the part of an earlier bill that a taxed advance paid off the bill's sum: it is a
    /// deducted sum of its own.
    fn split_bills(
        &self,
        earlier: &mut Vec<EarlierCredit>,
        taxed: &BTreeMap<VoucherId, bool>,
    ) -> Result<Option<Unsupported>, ApiError> {
        let mut by_bill: BTreeMap<VoucherId, Paise> = BTreeMap::new();
        for u in self
            .uses
            .iter()
            .filter(|u| u.voucher != self.current.id && u.date <= self.current.date)
        {
            let Some(rec) = self.advances.iter().find(|a| a.name == u.name) else {
                continue;
            };
            if taxed.get(&rec.voucher) == Some(&true) {
                let part = by_bill.entry(u.voucher).or_insert(Paise::ZERO);
                *part = add(*part, u.amount)?;
            }
        }
        for (id, part) in by_bill {
            let key = voucher_ref(id);
            let Some(at) = earlier
                .iter()
                .position(|e| e.id == key && e.nature == self.shape.nature)
            else {
                continue;
            };
            let Some(entry) = earlier.get_mut(at) else {
                continue;
            };
            let rest = sub(entry.amount, part)?;
            if rest.is_negative() {
                return Ok(Some(why(
                    format!("TDS on bill {key} set against an advance"),
                    "More is set against an advance than the bill's amount before GST. Correct \
                     the amounts.",
                )));
            }
            entry.amount = rest;
            let split = EarlierCredit {
                id: key,
                date: entry.date,
                nature: self.shape.nature,
                amount: part,
                tds_deducted: true,
            };
            earlier.retain(|e| !e.amount.is_zero());
            earlier.push(split);
        }
        Ok(None)
    }

    /// What the current voucher is set against, the part of its base taxed advances covered, and
    /// the part all advances covered.
    fn own_cover(
        &self,
        taxed: &BTreeMap<VoucherId, bool>,
    ) -> Result<(Vec<AdvanceCover>, Paise, Paise), ApiError> {
        let mut cover = Vec::new();
        let mut taxed_part = Paise::ZERO;
        let mut all = Paise::ZERO;
        for u in self.mine() {
            let Some(rec) = self.advances.iter().find(|a| a.name == u.name) else {
                continue;
            };
            let was_taxed = taxed.get(&rec.voucher) == Some(&true);
            all = add(all, u.amount)?;
            if was_taxed {
                taxed_part = add(taxed_part, u.amount)?;
            }
            cover.push(AdvanceCover {
                voucher: voucher_ref(rec.voucher),
                name: u.name.clone(),
                amount: u.amount,
                taxed: was_taxed,
            });
        }
        Ok((cover, taxed_part, all))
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
    let mut earlier = earlier_credits(books, roles, current, shape.party)?;
    let advances = advances_of(books, roles, shape.party)?;
    if advances.is_empty() {
        return Ok(Outcome::Value(CreditBook {
            earlier,
            taxed_cover: Paise::ZERO,
            cover: Vec::new(),
        }));
    }
    let (uses, foreign) = uses_of(books, current, shape.party, &advances);
    let ctx = Ctx {
        current,
        shape,
        advances: &advances,
        uses: &uses,
        foreign: &foreign,
    };
    let is_bill = shape.bank.is_none();
    if is_bill {
        if let Some(u) = ctx.untied_advance()? {
            return Ok(Outcome::Unsupported(u));
        }
        if let Some(u) = ctx.untold_link()? {
            return Ok(Outcome::Unsupported(u));
        }
    }
    let taxed = match ctx.count_once(&mut earlier)? {
        Outcome::Value(t) => t,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    if let Some(u) = ctx.split_bills(&mut earlier, &taxed)? {
        return Ok(Outcome::Unsupported(u));
    }
    let (cover, taxed_cover, all) = ctx.own_cover(&taxed)?;
    if is_bill && all > shape.base {
        return Ok(Outcome::unsupported(
            format!("TDS on bill {} set against advances", ctx.bill()),
            "More is set against the advances than the bill's amount before GST. Set the bill \
             against the part of the advances that belongs to it.",
        ));
    }
    Ok(Outcome::Value(CreditBook {
        earlier,
        taxed_cover,
        cover,
    }))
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
    let Some(bill) = line.bills.iter_mut().nth(at) else {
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

/// `working` for a voucher set against advances: the parts they cover are kept with it, and
/// where tax is deducted the part a taxed advance covered is left out of the base (its tax was
/// deducted at the advance, at the rate of that date). The threshold tests were made on the whole
/// sum.
pub(super) fn net_of_cover(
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
                        "Tax was deducted on the advance, and a voucher with no nature of \
                         payment set against it (a refund, for example) is not worked out. \
                         Deduct by hand.",
                    )));
                }
            }
        }
        Ok(None)
    }
}
