//! Inserting, adding and duplicating a voucher in a list (round s102).
//!
//! The Day Book page: with automatic numbering an inserted voucher "takes the position and
//! number you're inserting at" and the later vouchers of the type are renumbered; a duplicate
//! keeps the original's voucher type and, on the same date, takes the next available number
//! (<https://help.tallysolutions.com/day-book-tally/>, read 2026-12-20). The keys are Alt+I "To
//! insert a voucher in a report", Alt+2 "To create an entry in the report, by duplicating a
//! voucher" and Alt+A "To add a voucher in a report"
//! (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-12-20).
//!
//! Round s103 adds Alt+A and Alt+2 that renumber: [`Api::add_preview`] and [`Api::add_voucher`] give
//! a voucher added on its date the number after the last voucher of its type dated on or before
//! it, and a held number gives a choice (the preview's `held`) and not a refusal.
//!
//! The engine does the numbering ([`ledgerly_engine::vouchers::insert_voucher_indexed`]). This
//! module adds what only the facade can see: the audit log. A voucher that would be renumbered
//! is held back, and the insertion refused with that voucher named, when
//!
//! * an e-invoice or e-way bill record was kept for it (the number is on the portal's record);
//! * it is dated in a month a return was marked filed for (the books record the month, not which
//!   vouchers the return took, so every voucher of the month counts), or in a period whose GSTR-1
//!   was recorded as filed (round s110);
//! * another voucher of the same party names it by number in its reference (a credit or debit
//!   note against an invoice).
//!
//! Bill names, advances, bank matches, reverse-charge documents and e-invoice records name a
//! voucher by its id or by a name stored with the bill, never by the number text, so a renumbered
//! voucher is still the one they mean. A deletion that closes the gap asks the same questions
//! (round s104, `Api::deletion_preview`) and gives the user the choice of keeping the later
//! numbers.

use std::collections::BTreeSet;

use ledgerly_core::{Date, LedgerId, Outcome, Period, VoucherId};
use ledgerly_engine::vouchers::Placement;
use ledgerly_model::{Books, ThinVec, Voucher, VoucherStatus};
use ledgerly_store::Event;

use crate::command::{Command, CommandResult};
use crate::error::ApiError;
use crate::facade::Api;
use crate::gst_filing::GstFiling;

/// What lies outside the books about the vouchers an insertion would renumber.
pub(crate) struct Holds {
    /// Vouchers an e-invoice or e-way bill record was kept for.
    edoc: BTreeSet<VoucherId>,
    /// The first days of the return periods marked filed.
    filed: Vec<Date>,
    /// The periods GSTR-1 was recorded as filed for.
    gstr1: Vec<Period>,
    /// How many months a return period covers.
    span: i32,
    /// The (party, reference) pairs other vouchers carry.
    cited: BTreeSet<(LedgerId, String)>,
}

/// A date's month as one number.
fn month_index(date: Date) -> i32 {
    date.year()
        .saturating_mul(12)
        .saturating_add(i32::from(u8::from(date.month())))
}

/// How many months a return covers.
fn months_of(filing: Option<GstFiling>) -> i32 {
    match filing {
        Some(GstFiling::Quarterly) => 3,
        Some(GstFiling::Monthly) | None => 1,
    }
}

impl Holds {
    /// Reads the audit log and the books.
    pub(crate) fn read(api: &Api, books: &Books) -> Result<Self, ApiError> {
        let mut edoc = BTreeSet::new();
        let mut filed = Vec::new();
        for record in api.journal()?.iter() {
            if let Event::EDocRecorded(event) = &record.event {
                edoc.insert(event.voucher());
            } else if let Event::Gstr3bFiled { period_start, .. } = &record.event {
                filed.push(*period_start);
            }
        }
        let mut span = months_of(api.gst_filing()?);
        // With several GSTINs, the longest period of any of them (round s110).
        for r in &books.company.registrations {
            span = span.max(months_of(api.gst_filing_of(&r.gstin)?));
        }
        let mut cited = BTreeSet::new();
        for other in books.vouchers.values() {
            if let (Some(party), Some(reference)) = (other.party, other.reference.as_deref()) {
                cited.insert((party, reference.trim().to_owned()));
            }
        }
        let gstr1 = api.all_gstr1_filed()?.iter().map(|f| f.period).collect();
        Ok(Holds {
            edoc,
            filed,
            gstr1,
            span,
            cited,
        })
    }

    /// Why voucher `v`'s number is not the books' to change, if it is not.
    pub(crate) fn why(&self, v: &Voucher) -> Option<String> {
        if self.edoc.contains(&v.id) {
            return Some("has an e-invoice or e-way bill record".to_owned());
        }
        let month = month_index(v.date);
        let supplied = v.rare.supply_date.unwrap_or(v.date);
        let in_gstr1 = self.gstr1.iter().any(|p| p.contains(supplied));
        if in_gstr1
            || self.filed.iter().any(|start| {
                let gap = month.saturating_sub(month_index(*start));
                (0..self.span).contains(&gap)
            })
        {
            return Some("is in a return marked filed".to_owned());
        }
        let named = match (v.party, v.number.as_deref()) {
            (Some(party), Some(number)) => self.cited.contains(&(party, number.trim().to_owned())),
            (Some(_) | None, Some(_) | None) => false,
        };
        if named {
            Some("is named by its number on another voucher".to_owned())
        } else {
            None
        }
    }
}

/// What an insertion would change, worked out and not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsertionPreview {
    /// The number the new voucher takes.
    pub number: String,
    /// How many vouchers change number.
    pub moved: usize,
    /// The lowest number that changes, as (old, new).
    pub first: Option<(String, String)>,
    /// The highest number that changes, as (old, new).
    pub last: Option<(String, String)>,
    /// Why the vouchers that would have to change number cannot (the voucher is named), when the
    /// voucher was added on its date ([`Api::add_preview`]): `number` is then the next free number
    /// and nothing else changes, and the user is asked to take it or go back.
    pub held: Option<String>,
}

fn number_text(v: &Voucher) -> String {
    v.number.as_deref().unwrap_or_default().to_owned()
}

impl Api {
    /// What inserting `voucher` before the stored voucher `before` would do: the number it takes
    /// and how many other vouchers change number, with the first and last change. Nothing is
    /// written. `Unsupported` names the voucher that stops the insertion.
    ///
    /// # Errors
    /// [`ApiError::Engine`] when the engine refuses the voucher; [`ApiError::Stale`] or
    /// [`ApiError::Store`] when the books cannot be read.
    pub fn insertion_preview(
        &self,
        voucher: Voucher,
        before: VoucherId,
    ) -> Result<Outcome<InsertionPreview>, ApiError> {
        let events = match self.plan(Command::InsertVoucher { voucher, before })? {
            Outcome::Value(events) => events,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut changes: Vec<(String, String)> = Vec::new();
        let mut number = String::new();
        for event in &events {
            if let Event::VoucherAltered { before, after } = event {
                changes.push((number_text(before), number_text(after)));
            } else if let Event::VoucherPosted(posted) = event {
                number = number_text(posted);
            }
        }
        Ok(Outcome::Value(InsertionPreview {
            number,
            moved: changes.len(),
            first: changes.last().cloned(),
            last: changes.first().cloned(),
            held: None,
        }))
    }

    /// Inserts `voucher` before the stored voucher `before`: one change, in the audit trail as
    /// the moved vouchers' alterations and the posting.
    ///
    /// `expected` is what the user was shown ([`Api::insertion_preview`]); when it is given and
    /// the books now give another answer (somebody saved in between), nothing is saved and the
    /// outcome is `Unsupported`, so the user is never given other numbers than the ones asked
    /// about.
    ///
    /// # Errors
    /// As [`Api::execute`].
    pub fn insert_voucher(
        &mut self,
        voucher: Voucher,
        before: VoucherId,
        expected: Option<&InsertionPreview>,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        if let Some(asked) = expected {
            match self.insertion_preview(voucher.clone(), before)? {
                Outcome::Value(now) if now == *asked => {}
                Outcome::Value(_) => {
                    return Ok(Outcome::unsupported(
                        "inserting a voucher",
                        "the numbers changed since you were asked; save again to see which \
                         vouchers change now",
                    ));
                }
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            }
        }
        self.execute(Command::InsertVoucher { voucher, before })
    }

    /// What adding `voucher` on its date would do (round s103; Alt+A and Alt+2): the number it
    /// takes and how many other vouchers change number. Nothing is written.
    ///
    /// Under Renumber Vouchers it takes the number after the last voucher of its type, series and
    /// numbering period dated on or before its date, and the later ones move up; otherwise it takes
    /// the next free number and nothing moves. When a voucher that would move cannot (locked,
    /// filed, e-invoiced, named by another voucher), the preview says so in `held` and gives the
    /// next free number: adding is never refused for that. `Unsupported` is for refusals that
    /// have nothing to do with numbers (a missing ledger, a tax rule).
    ///
    /// # Errors
    /// [`ApiError::Engine`] when the engine refuses the voucher; [`ApiError::Stale`] or
    /// [`ApiError::Store`] when the books cannot be read.
    pub fn add_preview(&self, voucher: Voucher) -> Result<Outcome<InsertionPreview>, ApiError> {
        match self.placement(&voucher)? {
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
            Outcome::Value(Placement::Before(before)) => self.insertion_preview(voucher, before),
            Outcome::Value(Placement::Next) => self.next_number_preview(voucher, None),
            Outcome::Value(Placement::Held(why)) => self.next_number_preview(voucher, Some(why)),
        }
    }

    /// The preview of posting `voucher` as a new voucher under the next free number.
    fn next_number_preview(
        &self,
        voucher: Voucher,
        held: Option<String>,
    ) -> Result<Outcome<InsertionPreview>, ApiError> {
        let events = match self.plan(Command::PostVoucher(voucher))? {
            Outcome::Value(events) => events,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut number = String::new();
        for event in &events {
            if let Event::VoucherPosted(posted) = event {
                number = number_text(posted);
            }
        }
        Ok(Outcome::Value(InsertionPreview {
            number,
            moved: 0,
            first: None,
            last: None,
            held,
        }))
    }

    /// Adds `voucher` on its date: where [`Api::add_preview`] says it goes, in one change.
    ///
    /// `expected` is what the user was shown; when it is given and the books now give another
    /// answer, nothing is saved and the outcome is `Unsupported`. A voucher whose preview says
    /// `held` is saved under the next free number, as the user chose; no other number changes.
    ///
    /// # Errors
    /// As [`Api::execute`].
    pub fn add_voucher(
        &mut self,
        voucher: Voucher,
        expected: Option<&InsertionPreview>,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        if let Some(asked) = expected {
            match self.add_preview(voucher.clone())? {
                Outcome::Value(now) if now == *asked => {}
                Outcome::Value(_) => {
                    return Ok(Outcome::unsupported(
                        "adding a voucher",
                        "the numbers changed since you were asked; save again to see which \
                         vouchers change now",
                    ));
                }
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            }
        }
        match self.placement(&voucher)? {
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
            Outcome::Value(Placement::Before(before)) => {
                self.execute(Command::InsertVoucher { voucher, before })
            }
            Outcome::Value(Placement::Next | Placement::Held(_)) => {
                self.execute(Command::PostVoucher(voucher))
            }
        }
    }

    /// A new voucher made from stored voucher `id`, dated `date` (the original's date when
    /// `None`): its type, party, narration, lines and GST block are kept; its number, its id, its
    /// import identity, the bank date of its bank lines and the bill references of its lines (a
    /// new reference named after the first voucher, a settlement of a bill) are not. An e-invoice
    /// or e-way bill record belongs to the first voucher's id, so the copy has none. Save it
    /// with [`Api::add_voucher`]: it takes the number after the last voucher of its type on or
    /// before its date. The TDS or TCS saving worked out on the first is taken back out: work the
    /// copy's out with [`Api::apply_tax_at_source`] before saving it. `Unsupported` for a
    /// cancelled voucher, which has no lines, and for one a screen made from other vouchers (see
    /// [`duplicate_in`]).
    ///
    /// # Errors
    /// [`ApiError::UnknownVoucher`] when `id` is not stored; [`ApiError::Stale`] or
    /// [`ApiError::Store`] when the books cannot be read.
    pub fn duplicate_voucher(
        &self,
        id: VoucherId,
        date: Option<Date>,
    ) -> Result<Outcome<Voucher>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let stored = books
            .vouchers
            .get(&id)
            .ok_or(ApiError::UnknownVoucher { id: id.0 })?;
        duplicate_in(books, stored, date)
    }
}

/// The marks of a voucher drafted from others: the deductions, salaries or tax of a month it is
/// for. A copy with the mark would say the same ones are paid or raised twice, and one without it
/// would post their amounts with nothing to say what they are.
const DRAWN_FROM_OTHERS: [(&str, &str); 6] = [
    (crate::tds::payment::CHALLAN_KEY, "a payment of TDS or TCS"),
    (
        crate::payroll::form138::SALARY_CHALLAN_KEY,
        "a payment of salary tax",
    ),
    (crate::payroll::vouchers::PAYROLL_KEY, "a payroll voucher"),
    (
        crate::rcm_journal::RCM_ADJUSTMENT_KEY,
        "a reverse-charge liability journal",
    ),
    (
        crate::rcm_journal::RCM_PAYMENT_KEY,
        "a payment of reverse-charge tax",
    ),
    (
        ledgerly_gst::itc_adjustment::ITC_ADJUSTMENT_KEY,
        "an input credit adjustment",
    ),
];

/// [`duplicate_of`] in `books`: the copy without the TDS or TCS saving worked out on the first.
/// `Unsupported` for a cancelled voucher, and for one drafted from other vouchers (a tax payment,
/// a payroll voucher, a reverse-charge or input credit journal), which its own screen drafts.
///
/// # Errors
/// [`ApiError::Tds`] on overflow.
pub fn duplicate_in(
    books: &Books,
    stored: &Voucher,
    date: Option<Date>,
) -> Result<Outcome<Voucher>, ApiError> {
    const WHAT: &str = "duplicating a voucher";
    match stored.status {
        VoucherStatus::Cancelled => {
            return Ok(Outcome::unsupported(
                WHAT,
                "a cancelled voucher has no lines to copy",
            ));
        }
        VoucherStatus::Regular | VoucherStatus::Optional | VoucherStatus::PostDated => {}
    }
    let drawn = DRAWN_FROM_OTHERS
        .iter()
        .find(|(key, _)| stored.rare.extra.contains_key(*key));
    if let Some((_, kind)) = drawn {
        return Ok(Outcome::unsupported(
            WHAT,
            format!(
                "it is {kind}, whose amounts are drawn from the vouchers it is for; make the new \
                 one from its own screen"
            ),
        ));
    }
    crate::tds::voucher::before_tax(books, duplicate_of(stored, date))
}

/// The copy of `stored` a duplicate starts from: no id, number or import identity, the bank date
/// and bill references of its lines and the days its goods were supplied, accepted and paid for
/// dropped (they would set the rate, the return and the last day to pay of the new voucher), and `date` in place of its date when given.
#[must_use]
pub fn duplicate_of(stored: &Voucher, date: Option<Date>) -> Voucher {
    let mut copy = stored.clone();
    copy.id = VoucherId(0);
    copy.number = None;
    copy.tally = None;
    if copy.rare.supply_date.is_some() {
        copy.rare.supply_date = None;
    }
    if copy.rare.acceptance_date.is_some() {
        copy.rare.acceptance_date = None;
    }
    if copy.rare.payment_date.is_some() {
        copy.rare.payment_date = None;
    }
    copy.rare.shrink();
    if let Some(day) = date {
        copy.date = day;
    }
    for line in &mut copy.ledger_lines {
        line.bills = ThinVec::new();
        if let Some(bank) = line.rare.bank_mut() {
            bank.bank_date = None;
        }
    }
    copy
}
