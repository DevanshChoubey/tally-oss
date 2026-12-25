//! The tax on advances received, for GSTR-1 Tables 11A and 11B and GSTR-3B 3.1(a) (round s97).
//!
//! # What is built
//!
//! A receipt that carries an Advance bill reference is an advance. Its GST details are kept with
//! it ([`crate::advance`]). One function ([`AdvanceBook::build`]) reads every advance of the books,
//! the sales invoices set against it (an Agst Ref of the advance's name on the party's line) and
//! the tax of each, so GSTR-1 and GSTR-3B take the same figures from it.
//!
//! # Rules and sources (read 2026-12-20)
//!
//! * **11A** is "tax liability arising on account of Time of Supply without issuance of Invoice
//!   in the same period": the advances received in the period, less what an invoice of the same
//!   period set against them, by place of supply and rate. **11B** is the advance received in an
//!   earlier period and adjusted against supplies shown in this period (GSTN manual "Creation of
//!   Outward Supplies Return in GSTR-1", <https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm>).
//!   An advance received and invoiced in one period is in neither table: the invoice carries its
//!   tax. The place of supply gives intra-State (central and state tax) or inter-State (integrated
//!   tax); the 11B figure is "Gross Advance Adjusted (excluding tax)" there.
//! * **Tax on the advance**: the amount received includes the tax (the accounting product's help,
//!   <https://help.tallysolutions.com/advances-received/>: "Advance Amount, which includes GST"),
//!   so a head's tax is the amount times that head's percent over 100 plus the rate. No page read
//!   gives a rounding rule for an advance, so this module chooses one and says so: **each head of
//!   each advance is rounded half up to the paisa once**, on the whole advance; the part set
//!   against an invoice takes its share by cumulative proportion (the tax of the amount adjusted
//!   so far, rounded, less what earlier parts took), so the parts and what is left always add up
//!   to the advance's tax to the paisa. The taxable value of a row is the amount less its tax.
//! * **GSTR-3B 3.1(a)** is filled from GSTR-1 Tables 4, 5, 6C, 7 and the 11A and 11B rows (GSTR-3B
//!   user guide, <https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm>: `11_I_A1` and `11_I_A2`
//!   "Advance amount received in the tax period", `11_I_B1` and `11_I_B2` "received in earlier tax
//!   period and adjusted against supplies being shown in this tax period"; "Negative values, if
//!   any, shall not be considered"). The invoice carries its full tax, so the advance's tax is
//!   added when received and taken off when adjusted: each rupee of tax is counted once.
//! * **Goods** bear no tax on the advance (Notification 66/2017-Central Tax), **rate not known**
//!   is 18% (Rule 50 proviso): both are pack entries (`advance.goods`, `advance.rate_not_known`).
//!
//! # What is refused, naming the voucher
//!
//! A receipt with no GST details or with details that do not read; a party that is an SEZ unit, a
//! person outside India or a UIN holder (the tables have no source for them); an advance under
//! reverse charge; a post-dated receipt; a rate with no verified slab on the date of receipt; one
//! receipt with Advance references of two parties; two receipts with one advance name for one
//! party that an invoice is set against (which receipt it takes is not known); an invoice dated
//! before the receipt or taking more than is left of the advance; and anything else set against a
//! taxed advance than a sales invoice: a refund (a payment), a credit note, a journal (no page read says
//! how Tables 11A and 11B show a refund voucher, and the portal's table 11 has no refund
//! column). A new bill of an advance's name on a sales invoice is refused too: it would be the
//! advance's own bill, and the books cannot say whether it settles it.
//!
//! A refusal stops only the returns it touches. Table 11A of the month of receipt depends on the
//! receipt and on that month's invoices, so a refund or a wrong entry of a later month stops that
//! later month and leaves the month of receipt as it was filed. An advance whose receipt is in
//! doubt (a shared name, an invoice dated before it) stops the month of the receipt and the month
//! of every entry set against it, because the tables of both would be short.
//!
//! A cancelled receipt is not an advance. If its tax was in a return filed earlier, taking it
//! off needs an amendment: [`crate::gstr1_amend`] compares the books with the returns recorded
//! as filed.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{
    Date, Decimal, DrCr, Gstin, LedgerId, MoneyError, Outcome, Paise, Period, RoundingRule,
    StateCode, Unsupported, VoucherId, round_rupees_to_paise,
};
use ledgerly_model::{
    BaseVoucherKind, BillRefKind, Books, RegistrationType, Voucher, VoucherStatus,
};

use crate::GstError;
use crate::advance::{ADVANCE_KEY, AdvanceDetails, AdvanceRate};
use crate::compute::{Slab, find_slab};
use crate::pack::{RulePack, RuleSet};
use crate::registration::registration_books_checked;

/// Pack entry id of the rate of an advance whose rate is not known (parameter `percent`).
pub const RATE_NOT_KNOWN_ID: &str = "advance.rate_not_known";

/// Pack entry id that says an advance for goods bears no tax.
pub const GOODS_ID: &str = "advance.goods";

/// Tax of an advance, or of a part of one, by head. State and union territory tax share a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AdvanceTax {
    /// Integrated tax, for an inter-State supply.
    pub integrated: Paise,
    /// Central tax, for an intra-State supply.
    pub central: Paise,
    /// State or union territory tax, for an intra-State supply.
    pub state_ut: Paise,
}

impl AdvanceTax {
    pub(crate) fn plus(self, other: AdvanceTax) -> Result<AdvanceTax, MoneyError> {
        Ok(AdvanceTax {
            integrated: self.integrated.checked_add(other.integrated)?,
            central: self.central.checked_add(other.central)?,
            state_ut: self.state_ut.checked_add(other.state_ut)?,
        })
    }

    pub(crate) fn minus(self, other: AdvanceTax) -> Result<AdvanceTax, MoneyError> {
        Ok(AdvanceTax {
            integrated: self.integrated.checked_sub(other.integrated)?,
            central: self.central.checked_sub(other.central)?,
            state_ut: self.state_ut.checked_sub(other.state_ut)?,
        })
    }

    /// The three heads added.
    ///
    /// # Errors
    /// [`MoneyError`] on overflow.
    pub fn total(self) -> Result<Paise, MoneyError> {
        self.integrated
            .checked_add(self.central)?
            .checked_add(self.state_ut)
    }
}

/// One row of Table 11A or 11B: the advances at one place of supply and one rate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvanceRow {
    /// The place of supply.
    pub place: StateCode,
    /// The rate in percent (the slab's integrated rate, for example 18).
    pub rate: Decimal,
    /// Whether the supply is inter-State (integrated tax) or intra-State.
    pub inter: bool,
    /// The amount received (11A) or set against invoices (11B), tax included.
    pub gross: Paise,
    /// The same without the tax: the amount less the tax of the row.
    pub taxable: Paise,
    /// The tax of the row.
    pub tax: AdvanceTax,
}

/// Why an advance, or an entry set against one, cannot be put in the tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvanceIssue {
    /// The voucher to correct.
    pub voucher: VoucherId,
    /// Its date, which decides the return it belongs to.
    pub date: Date,
    /// What is wrong and what to do, in plain words.
    pub reason: String,
}

/// Tables 11A and 11B of one period, and what stops them being whole.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AdvanceTables {
    /// Table 11A: advances received in the period and not invoiced in it, by place and rate.
    pub received: Vec<AdvanceRow>,
    /// Table 11B: advances of an earlier period set against invoices of this one.
    pub adjusted: Vec<AdvanceRow>,
    /// The receipts that make up Table 11A, in voucher order.
    pub received_vouchers: Vec<VoucherId>,
    /// Advances and entries of the period that could not be worked out, in voucher order. While
    /// there are any, the tables are short.
    pub issues: Vec<AdvanceIssue>,
}

impl AdvanceTables {
    /// `true` when there is nothing: no row and no issue.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.received.is_empty() && self.adjusted.is_empty() && self.issues.is_empty()
    }

    /// The refusal for a return that cannot go on while an advance is unsettled, naming the first
    /// voucher; `None` when there is no issue.
    #[must_use]
    pub fn refusal(&self, what: &str) -> Option<Unsupported> {
        let first = self.issues.first()?;
        Some(Unsupported {
            what: what.to_owned(),
            reason: format!(
                "{} advance entries are not worked out; first: {}",
                self.issues.len(),
                first.reason
            ),
        })
    }
}

/// The place, rate and head split of a taxed advance.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Taxed {
    pub(crate) place: StateCode,
    pub(crate) slab: Slab,
    pub(crate) inter: bool,
}

/// A part of an advance set against one invoice.
#[derive(Debug, Clone)]
struct Part {
    date: Date,
    gross: Paise,
    tax: AdvanceTax,
}

/// A taxed advance with the parts set against invoices.
#[derive(Debug, Clone)]
struct Counted {
    receipt: VoucherId,
    date: Date,
    gross: Paise,
    tax: AdvanceTax,
    taxed: Taxed,
    parts: Vec<Part>,
}

/// An entry that names an advance bill.
#[derive(Debug, Clone)]
pub(crate) struct Reference {
    pub(crate) voucher: VoucherId,
    pub(crate) date: Date,
    pub(crate) kind: BillRefKind,
    pub(crate) base: BaseVoucherKind,
    pub(crate) side: DrCr,
    pub(crate) amount: Paise,
    pub(crate) label: String,
}

/// A receipt with Advance references.
#[derive(Debug, Clone)]
pub(crate) struct Received {
    pub(crate) id: VoucherId,
    pub(crate) date: Date,
    pub(crate) party: LedgerId,
    pub(crate) label: String,
    pub(crate) bills: BTreeMap<String, Paise>,
    /// `Ok(None)`: no tax on it; `Err`: why it cannot be worked out.
    pub(crate) taxed: Result<Option<Taxed>, String>,
}

/// The advances of the books, worked out once for any period.
#[derive(Debug, Clone, Default)]
pub struct AdvanceBook {
    counted: Vec<Counted>,
    issues: Vec<AdvanceIssue>,
}

/// The Advance references of one receipt.
struct Found {
    party: Option<LedgerId>,
    bills: BTreeMap<String, Paise>,
    problem: Option<String>,
}

/// Names one voucher in a message: its number and date, never an amount.
fn label(v: &Voucher) -> String {
    match &v.number {
        Some(n) => format!("receipt {n} dated {}", v.date),
        None => format!("receipt dated {} (no number)", v.date),
    }
}

fn voucher_label(v: &Voucher) -> String {
    match &v.number {
        Some(n) => format!("voucher {n} dated {}", v.date),
        None => format!("voucher dated {} (no number)", v.date),
    }
}

fn base_of(books: &Books, v: &Voucher) -> Result<BaseVoucherKind, GstError> {
    books
        .masters
        .voucher_types
        .get(&v.type_id)
        .map(|t| t.base)
        .ok_or_else(|| GstError::NotFound {
            what: format!("voucher type {}", v.type_id.0),
        })
}

/// The date an invoice is reported on: its supply date, else its date (as GSTR-1 and GSTR-3B).
fn invoice_date(v: &Voucher) -> Date {
    v.rare.supply_date.unwrap_or(v.date)
}

/// The Advance references of a receipt, summed by name.
fn advance_bills(v: &Voucher) -> Result<Found, MoneyError> {
    let mut found = Found {
        party: None,
        bills: BTreeMap::new(),
        problem: None,
    };
    for line in &v.ledger_lines {
        for bill in line.bills.iter().filter(|b| b.kind == BillRefKind::Advance) {
            if bill.amount.side != DrCr::Cr && found.problem.is_none() {
                found.problem = Some(format!(
                    "{}: an advance must be on the credit side",
                    label(v)
                ));
            }
            match found.party {
                None => found.party = Some(line.ledger),
                Some(first) if first != line.ledger && found.problem.is_none() => {
                    found.problem = Some(format!(
                        "{}: advances of more than one party are on one receipt; enter a receipt for each party",
                        label(v)
                    ));
                }
                Some(_) => {}
            }
            let slot = found.bills.entry(bill.name.clone()).or_insert(Paise::ZERO);
            *slot = slot.checked_add(bill.amount.amount)?;
        }
    }
    Ok(found)
}

/// Why a receipt cannot be an advance of the tables, apart from its details.
fn receipt_problem(books: &Books, v: &Voucher, found: &Found) -> Option<String> {
    if let Some(problem) = &found.problem {
        return Some(problem.clone());
    }
    if v.status == VoucherStatus::PostDated {
        return Some(format!(
            "{}: a post-dated receipt is not reported until it is dated in the past; this is not decided yet",
            label(v)
        ));
    }
    if v.reverse_charge {
        return Some(format!(
            "{}: an advance under reverse charge is not built; leave it out of the return and enter it on the portal",
            label(v)
        ));
    }
    let party = books.masters.ledgers.get(&found.party?)?;
    let kind = party.party_on(v.date)?.registration;
    match kind {
        RegistrationType::Sez | RegistrationType::Overseas | RegistrationType::Uin => {
            Some(format!(
                "{}: an advance from `{}`, an SEZ unit, a party outside India or a UIN holder, is not built; enter it on the portal",
                label(v),
                party.name
            ))
        }
        RegistrationType::Regular
        | RegistrationType::Composition
        | RegistrationType::Unregistered
        | RegistrationType::Consumer => None,
    }
}

fn refuse(text: &str, u: &Unsupported) -> String {
    format!("{text}: {}", u.reason)
}

/// The rate of an advance whose rate is not known, from the pack.
fn unknown_rate(rules: &RuleSet) -> Result<Outcome<Decimal>, GstError> {
    let entry = match rules.get(RATE_NOT_KNOWN_ID) {
        Outcome::Value(e) => e,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let text = entry.params().get("percent").ok_or_else(bad_percent)?;
    Ok(Outcome::Value(
        text.parse::<Decimal>().map_err(|_| bad_percent())?,
    ))
}

fn bad_percent() -> GstError {
    GstError::Pack {
        reason: format!("entry `{RATE_NOT_KNOWN_ID}` has no readable `percent`"),
    }
}

/// The tax of a receipt from its details: `Ok(None)` when none is due, `Err` with why not.
fn taxed_of(
    v: &Voucher,
    supplier: StateCode,
    pack: &RulePack,
) -> Result<Result<Option<Taxed>, String>, GstError> {
    let name = label(v);
    let Some(text) = v.rare.extra.as_map().get(ADVANCE_KEY) else {
        return Ok(Err(format!(
            "{name}: the GST details of the advance are not entered; open the receipt and enter them (Alt+J), or its tax is missing from the return"
        )));
    };
    let details = match AdvanceDetails::parse(text) {
        Ok(d) => d,
        Err(why) => {
            return Ok(Err(format!(
                "{name}: the GST details of the advance cannot be read ({why}); enter them again"
            )));
        }
    };
    let rules = match pack.for_time_of_supply(v.date) {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Ok(Err(refuse(&name, &u))),
    };
    match details {
        AdvanceDetails::NotTaxable => Ok(Ok(None)),
        AdvanceDetails::Goods => match rules.get(GOODS_ID) {
            Outcome::Value(_) => Ok(Ok(None)),
            Outcome::Unsupported(u) => Ok(Err(refuse(&name, &u))),
        },
        AdvanceDetails::Services { rate, place } => {
            let percent = match rate {
                AdvanceRate::Percent(p) => p,
                AdvanceRate::NotKnown => match unknown_rate(&rules)? {
                    Outcome::Value(p) => p,
                    Outcome::Unsupported(u) => return Ok(Err(refuse(&name, &u))),
                },
            };
            let slab = match find_slab(&rules, percent)? {
                Outcome::Value(s) => s,
                Outcome::Unsupported(u) => return Ok(Err(refuse(&name, &u))),
            };
            Ok(Ok(Some(Taxed {
                place,
                slab,
                inter: place != supplier,
            })))
        }
    }
}

/// The tax of `gross`, which includes it: each head's percent over 100 plus the rate, rounded half
/// up once.
pub(crate) fn heads_of(gross: Paise, taxed: &Taxed) -> Result<AdvanceTax, GstError> {
    let divisor = Decimal::ONE_HUNDRED
        .checked_add(taxed.slab.igst)
        .ok_or(MoneyError::Overflow)?;
    let head = |percent: Decimal| -> Result<Paise, GstError> {
        let rupees = gross
            .to_rupees()
            .checked_mul(percent)
            .and_then(|x| x.checked_div(divisor))
            .ok_or(MoneyError::Overflow)?;
        Ok(round_rupees_to_paise(rupees, RoundingRule::HalfUpToPaise)?)
    };
    if taxed.inter {
        Ok(AdvanceTax {
            integrated: head(taxed.slab.igst)?,
            ..AdvanceTax::default()
        })
    } else {
        Ok(AdvanceTax {
            central: head(taxed.slab.cgst)?,
            state_ut: head(taxed.slab.sgst)?,
            ..AdvanceTax::default()
        })
    }
}

/// The share of `total` that `done` of `whole` carries, each head rounded half up.
pub(crate) fn share(total: AdvanceTax, done: Paise, whole: Paise) -> Result<AdvanceTax, GstError> {
    let head = |tax: Paise| -> Result<Paise, GstError> {
        let rupees = tax
            .to_rupees()
            .checked_mul(done.to_rupees())
            .and_then(|x| x.checked_div(whole.to_rupees()))
            .ok_or(MoneyError::Overflow)?;
        Ok(round_rupees_to_paise(rupees, RoundingRule::HalfUpToPaise)?)
    };
    Ok(AdvanceTax {
        integrated: head(total.integrated)?,
        central: head(total.central)?,
        state_ut: head(total.state_ut)?,
    })
}

/// Whether the registration `gstin` was composition on the voucher's date.
fn under_composition(books: &Books, gstin: &Gstin, v: &Voucher) -> bool {
    books
        .company
        .registrations
        .iter()
        .any(|r| r.gstin == *gstin && r.composition_on(v.date))
}

pub(crate) fn collect_received(
    books: &Books,
    gstin: &Gstin,
    pack: &RulePack,
) -> Result<Vec<Received>, GstError> {
    let supplier = gstin.state().ok_or_else(|| GstError::Invalid {
        field: "gstin".to_owned(),
        reason: format!("{gstin} has no state code"),
    })?;
    let mut out = Vec::new();
    for v in books.vouchers.values() {
        if !matches!(v.status, VoucherStatus::Regular | VoucherStatus::PostDated) {
            continue;
        }
        if base_of(books, v)? != BaseVoucherKind::Receipt {
            continue;
        }
        let found = advance_bills(v)?;
        let Some(party) = found.party else {
            continue;
        };
        let taxed = match receipt_problem(books, v, &found) {
            Some(problem) => Err(problem),
            None => taxed_of(v, supplier, pack)?.and_then(|taxed| match taxed {
                Some(_) if under_composition(books, gstin, v) => Err(format!(
                    "{}: the advance was received while the registration was composition, so no \
                     tax was paid on it at these rates; how it is adjusted after the change to \
                     regular is not worked out",
                    label(v)
                )),
                other => Ok(other),
            }),
        };
        out.push(Received {
            id: v.id,
            date: v.date,
            party,
            label: label(v),
            bills: found.bills,
            taxed,
        });
    }
    Ok(out)
}

/// The entries that name an advance bill of `received`, by party and name.
pub(crate) fn collect_references(
    books: &Books,
    received: &[Received],
) -> Result<BTreeMap<(LedgerId, String), Vec<Reference>>, GstError> {
    let mut names: BTreeMap<LedgerId, BTreeSet<&str>> = BTreeMap::new();
    for r in received {
        names
            .entry(r.party)
            .or_default()
            .extend(r.bills.keys().map(String::as_str));
    }
    let mut out: BTreeMap<(LedgerId, String), Vec<Reference>> = BTreeMap::new();
    for v in books.vouchers.values() {
        if !matches!(v.status, VoucherStatus::Regular | VoucherStatus::PostDated) {
            continue;
        }
        let base = base_of(books, v)?;
        for line in &v.ledger_lines {
            let Some(wanted) = names.get(&line.ledger) else {
                continue;
            };
            for bill in &line.bills {
                let settles = matches!(bill.kind, BillRefKind::Against | BillRefKind::New);
                if !settles || !wanted.contains(bill.name.as_str()) {
                    continue;
                }
                out.entry((line.ledger, bill.name.clone()))
                    .or_default()
                    .push(Reference {
                        voucher: v.id,
                        date: invoice_date(v),
                        kind: bill.kind,
                        base,
                        side: bill.amount.side,
                        amount: bill.amount.amount,
                        label: voucher_label(v),
                    });
            }
        }
    }
    Ok(out)
}

impl AdvanceBook {
    /// Works out the advances of `books` for the registration `gstin`.
    ///
    /// # Errors
    /// [`GstError::NotFound`] when a voucher names a voucher type that is not in the masters,
    /// [`GstError::Invalid`] when `gstin` has no state or the vouchers of a company with several
    /// GSTINs cannot be told apart ([`crate::registration`]), [`GstError::Pack`] when a pack entry that
    /// is read is malformed and [`GstError::Money`] on overflow.
    pub fn build(books: &Books, gstin: &Gstin, pack: &RulePack) -> Result<AdvanceBook, GstError> {
        let view = registration_books_checked(books, gstin)?;
        let books = view.as_ref();
        let mut book = AdvanceBook::default();
        let received = collect_received(books, gstin, pack)?;
        if received.is_empty() {
            return Ok(book);
        }
        let refs = collect_references(books, &received)?;
        let mut owners: BTreeMap<(LedgerId, &str), usize> = BTreeMap::new();
        for r in &received {
            for name in r.bills.keys() {
                *owners.entry((r.party, name.as_str())).or_insert(0) += 1;
            }
        }
        for r in &received {
            book.settle(r, &refs, &owners)?;
        }
        Ok(book)
    }

    fn issue(&mut self, voucher: VoucherId, date: Date, reason: String) {
        self.issues.push(AdvanceIssue {
            voucher,
            date,
            reason,
        });
    }

    /// An advance whose receipt is in doubt: the receipt and every entry set against it are named,
    /// each in its own month, because the tables of all of them would be short.
    fn doubt(&mut self, r: &Received, list: &[&Reference], why: &str) {
        self.issue(r.id, r.date, why.to_owned());
        for rf in list {
            let known = self.issues.iter().any(|i| i.voucher == rf.voucher);
            if !known {
                self.issue(rf.voucher, rf.date, why.to_owned());
            }
        }
    }

    /// One receipt: its tax, and the invoices set against it.
    fn settle(
        &mut self,
        r: &Received,
        refs: &BTreeMap<(LedgerId, String), Vec<Reference>>,
        owners: &BTreeMap<(LedgerId, &str), usize>,
    ) -> Result<(), GstError> {
        let taxed = match &r.taxed {
            Err(why) => {
                self.issue(r.id, r.date, why.clone());
                for name in r.bills.keys() {
                    for rf in refs.get(&(r.party, name.clone())).into_iter().flatten() {
                        let text = format!(
                            "{}: set against the advance of {}, which cannot be worked out, so Table 11B is short",
                            rf.label, r.label
                        );
                        self.issue(rf.voucher, rf.date, text);
                    }
                }
                return Ok(());
            }
            Ok(None) => return Ok(()),
            Ok(Some(taxed)) => taxed,
        };
        for (name, amount) in &r.bills {
            let key = (r.party, name.clone());
            let list: Vec<&Reference> =
                refs.get(&key).map_or_else(Vec::new, |l| l.iter().collect());
            let shared = owners.get(&(r.party, name.as_str())).copied().unwrap_or(0) > 1;
            if let Some(counted) = self.count(r, *amount, taxed, &list, shared)? {
                self.counted.push(counted);
            }
        }
        Ok(())
    }

    /// The advance with its parts, or `None` after saying why not.
    fn count(
        &mut self,
        r: &Received,
        amount: Paise,
        taxed: &Taxed,
        list: &[&Reference],
        shared: bool,
    ) -> Result<Option<Counted>, GstError> {
        if shared && !list.is_empty() {
            let text = format!(
                "{}: its advance name is also on another receipt of the same party, so which advance an invoice settles is not known; give each advance its own name",
                r.label
            );
            self.doubt(r, list, &text);
            return Ok(None);
        }
        if let Some(early) = list.iter().find(|rf| is_adjustment(rf) && rf.date < r.date) {
            let text = format!(
                "{}: set against the advance of {} but is dated before the receipt",
                early.label, r.label
            );
            self.doubt(r, list, &text);
            return Ok(None);
        }
        let total = heads_of(amount, taxed)?;
        let mut ordered: Vec<&Reference> = list.to_vec();
        ordered.sort_by_key(|rf| (rf.date, rf.voucher));
        let mut parts = Vec::new();
        let (mut done, mut before) = (Paise::ZERO, AdvanceTax::default());
        for rf in ordered {
            if !is_adjustment(rf) {
                let text = format!(
                    "{}: set against the advance of {}. Only a sales invoice can be set against an advance; a refund, a credit note or a journal is not built, so the tax on this advance is not settled",
                    rf.label, r.label
                );
                self.issue(rf.voucher, rf.date, text);
                continue;
            }
            let taken = done.checked_add(rf.amount)?;
            if taken > amount {
                let text = format!(
                    "{}: set against the advance of {} but takes more than is left of the advance",
                    rf.label, r.label
                );
                self.issue(rf.voucher, rf.date, text);
                continue;
            }
            done = taken;
            let upto = share(total, done, amount)?;
            parts.push(Part {
                date: rf.date,
                gross: rf.amount,
                tax: upto.minus(before)?,
            });
            before = upto;
        }
        Ok(Some(Counted {
            receipt: r.id,
            date: r.date,
            gross: amount,
            tax: total,
            taxed: *taxed,
            parts,
        }))
    }

    /// Tables 11A and 11B of `period`, with the issues dated in it.
    ///
    /// # Errors
    /// [`GstError::Money`] on overflow.
    pub fn tables(&self, period: Period) -> Result<AdvanceTables, GstError> {
        let mut received = RowSums::default();
        let mut adjusted = RowSums::default();
        let mut vouchers = Vec::new();
        for c in &self.counted {
            let in_period = c.parts.iter().filter(|p| period.contains(p.date));
            if period.contains(c.date) {
                let (mut gross, mut tax) = (c.gross, c.tax);
                for part in in_period {
                    gross = gross.checked_sub(part.gross)?;
                    tax = tax.minus(part.tax)?;
                }
                if !gross.is_zero() {
                    received.add(c, gross, tax)?;
                    vouchers.push(c.receipt);
                }
            } else if c.date < period.from() {
                for part in in_period {
                    adjusted.add(c, part.gross, part.tax)?;
                }
            }
        }
        vouchers.sort();
        let mut issues: Vec<AdvanceIssue> = self
            .issues
            .iter()
            .filter(|i| period.contains(i.date))
            .cloned()
            .collect();
        issues.sort_by_key(|i| (i.voucher, i.date));
        Ok(AdvanceTables {
            received: received.rows()?,
            adjusted: adjusted.rows()?,
            received_vouchers: vouchers,
            issues,
        })
    }
}

/// A sales invoice's debit, set against the advance.
pub(crate) fn is_adjustment(rf: &Reference) -> bool {
    rf.kind == BillRefKind::Against && rf.base == BaseVoucherKind::Sales && rf.side == DrCr::Dr
}

/// Rows being summed by place and rate.
#[derive(Default)]
struct RowSums(BTreeMap<(StateCode, Decimal), AdvanceRow>);

impl RowSums {
    fn add(&mut self, c: &Counted, gross: Paise, tax: AdvanceTax) -> Result<(), GstError> {
        let key = (c.taxed.place, c.taxed.slab.igst);
        let row = self.0.entry(key).or_insert_with(|| AdvanceRow {
            place: c.taxed.place,
            rate: c.taxed.slab.igst,
            inter: c.taxed.inter,
            gross: Paise::ZERO,
            taxable: Paise::ZERO,
            tax: AdvanceTax::default(),
        });
        row.gross = row.gross.checked_add(gross)?;
        row.tax = row.tax.plus(tax)?;
        Ok(())
    }

    /// The rows in order of place and rate, each with its taxable value (the amount less the tax).
    fn rows(self) -> Result<Vec<AdvanceRow>, GstError> {
        let mut out = Vec::new();
        for mut row in self.0.into_values() {
            row.taxable = row.gross.checked_sub(row.tax.total()?)?;
            out.push(row);
        }
        Ok(out)
    }
}

/// Tables 11A and 11B of `period` for the registration `gstin`: [`AdvanceBook::build`] then
/// [`AdvanceBook::tables`].
///
/// # Errors
/// As [`AdvanceBook::build`].
pub fn advance_tables(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    pack: &RulePack,
) -> Result<AdvanceTables, GstError> {
    AdvanceBook::build(books, gstin, pack)?.tables(period)
}
