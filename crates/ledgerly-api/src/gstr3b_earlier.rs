//! What earlier returns recorded as filed do to the GSTR-3B of a period, and the GSTR-1A of a
//! period whose GSTR-1 is recorded (round s111). The rules and sources are in
//! [`ledgerly_gst::gstr3b_amend`] and [`ledgerly_gst::gstr1a_tables`].

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, EventSeq, Gstin, Outcome, Period, VoucherId};
use ledgerly_gst::gstr1_amend::{
    AmendmentIssue, AmendmentRequest, AmendmentTables, Amendments, Amounts, FiledGstr1,
    PeriodTables, amendment_tables, period_tables,
};
use ledgerly_gst::gstr1a_tables::gstr1a_tables;
use ledgerly_gst::gstr3b::Gstr3bWorking;
use ledgerly_gst::gstr3b_amend::{
    EarlierReturns, OwnGstr3b, count, earlier_returns, outward_value_of_period, settle,
};
use ledgerly_model::{Books, MasterSnapshot};
use ledgerly_store::{AuditRecord, Event};

use crate::error::ApiError;
use crate::events::read_all;
use crate::facade::Api;
use crate::gst::{Gstr1Return, bundled_pack};
use crate::gstr1_filed::filed_key;
use crate::gstr1_sections::TaxableAgreement;
use crate::recon::same_gstin;

impl Api {
    /// The amendments and late documents of earlier returns that the GSTR-1 of `gstin` for `period`
    /// carries, as [`Api::gstr3b`] adds them to table 3.1: less what the GSTR-3B of their own months
    /// had when it was filed. When that GSTR-1 is itself recorded as filed they are the ones filed
    /// in it, else what the books now differ by. Empty for a company that records no filed return.
    /// [`EarlierReturns::refused`] when it is not known whether a correction belongs in `period`: the
    /// GSTR-3B of its month is not recorded as filed, or a return between the two is not. The time
    /// limit of CGST Act s.37(3) is tested on the first day after `period`;
    /// [`Api::gstr1_amendments`] tests it on the day the return is filed.
    ///
    /// # Errors
    /// As [`Api::gstr1_amendments`].
    pub fn earlier_returns(
        &self,
        gstin: &Gstin,
        period: Period,
    ) -> Result<EarlierReturns, ApiError> {
        let mut filed = self.all_gstr1_filed()?;
        filed.retain(|f| f.gstin == *gstin);
        filed.sort_by_key(|f| f.period);
        if let Some(at) = filed.iter().position(|f| f.period == period) {
            return self.earlier_of_filed(gstin, &filed, at);
        }
        // Nothing is recorded before this period, or a later return already is: its own
        // amendments are not known, and the later ones are compared from there.
        let Some(last) = filed.last().filter(|f| f.period.to() < period.from()) else {
            return Ok(EarlierReturns::default());
        };
        let tables = match self.compared(gstin, period, &filed)? {
            Ok(tables) => tables,
            Err(why) => return Ok(EarlierReturns::not_compared(why)),
        };
        if tables.amendments.is_empty() {
            return Ok(earlier_returns(&tables.amendments, &tables.issues)?);
        }
        let log = read_all(self.store())?;
        let unsure = unsure(&log, &filed, &tables.amendments);
        let mut out = self.settled(gstin, &filed, &log, (&tables, &unsure))?;
        let follows = last.period.to().next_day() == Some(period.from());
        if !follows && (out.refused.is_some() || moves(&out)) {
            let which = first_named(&tables.amendments);
            out = out.refused_for(format!(
                "{which} differs from the GSTR-1 it was filed in or was left out of it, and its tax belongs in the first return after that one. GSTR-1 is recorded as filed only up to {}, so it is not known whether a return before this one has it; record the returns between them as filed (ledgerly gstr1-filed record)",
                last.period.to()
            ));
        }
        Ok(out)
    }

    /// The corrections filed in the return `filed[at]`.
    fn earlier_of_filed(
        &self,
        gstin: &Gstin,
        filed: &[FiledGstr1],
        at: usize,
    ) -> Result<EarlierReturns, ApiError> {
        let (before, own) = (filed.get(..at).unwrap_or_default(), filed.get(at));
        let Some(own) = own else {
            return Ok(EarlierReturns::default());
        };
        let mut tables = AmendmentTables {
            amendments: own.amendments.clone(),
            ..AmendmentTables::default()
        };
        if tables.amendments.is_empty() && (own.tells_late || before.is_empty()) {
            return Ok(EarlierReturns::default());
        }
        let log = read_all(self.store())?;
        if !own.tells_late
            && !before.is_empty()
            && let Ok(now) = self.compared(gstin, own.period, before)?
        {
            // A record of version 1.1.0 does not say whether these went in it.
            let late = Amendments {
                late: now.amendments.late,
                ..Amendments::default()
            };
            for (voucher, reason) in unsure(&log, filed.get(..=at).unwrap_or_default(), &late) {
                let of = late.late.iter().find(|l| l.document.voucher == voucher);
                tables.issues.extend(of.map(|l| AmendmentIssue {
                    period: l.period,
                    voucher: Some(voucher),
                    reason,
                }));
            }
        }
        self.settled(gstin, before, &log, (&tables, &BTreeMap::new()))
    }

    /// The amendment tables of `period` against `filed`, or why there are none.
    fn compared(
        &self,
        gstin: &Gstin,
        period: Period,
        filed: &[FiledGstr1],
    ) -> Result<Result<AmendmentTables, String>, ApiError> {
        let annual = self.annual_returns_filed(gstin)?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Err(u.reason)),
        };
        let ask = AmendmentRequest {
            gstin,
            period,
            // The time limit is tested on the first day after the period, when its return can first
            // be filed; the clock says nothing of the day an old period's return was filed.
            on: period.to(),
            filed,
            annual: &annual,
        };
        Ok(match amendment_tables(books, &bundled_pack()?, ask)? {
            Outcome::Value(tables) => Ok(tables),
            Outcome::Unsupported(u) => Err(u.reason),
        })
    }

    /// The change of `tables` to table 3.1, less what the GSTR-3B of their own months had.
    fn settled(
        &self,
        gstin: &Gstin,
        filed: &[FiledGstr1],
        log: &[AuditRecord],
        (tables, unsure): (&AmendmentTables, &BTreeMap<VoucherId, String>),
    ) -> Result<EarlierReturns, ApiError> {
        let found = &tables.amendments;
        let periods: BTreeSet<Period> = (found.documents.iter().map(|d| d.period))
            .chain(found.late.iter().map(|l| l.period))
            .chain(found.rows.iter().map(|r| r.period))
            .collect();
        let mut own = BTreeMap::new();
        for period in periods {
            own.insert(period, self.own_gstr3b(gstin, period, filed, log)?);
        }
        let settled = settle(found, &own, unsure)?;
        let mut out = if settled.refused.is_some() {
            earlier_returns(&Amendments::default(), &tables.issues)?
        } else {
            earlier_returns(&settled.amendments, &tables.issues)?
        };
        out.listed = count(found);
        out.paid_there = settled.paid_there;
        out.refused = settled.refused;
        Ok(out)
    }

    /// What the GSTR-3B of `gstin` for `period` had when it was filed: the books as the log has
    /// them on that day.
    fn own_gstr3b(
        &self,
        gstin: &Gstin,
        period: Period,
        filed: &[FiledGstr1],
        log: &[AuditRecord],
    ) -> Result<OwnGstr3b, ApiError> {
        let what = format!("GSTR-3B of {} to {}", period.from(), period.to());
        let Some((early, late)) = when_filed(log, gstin, period) else {
            return Ok(OwnGstr3b::Unknown(format!(
                "it belongs to an earlier month, and {what} is not recorded as filed, so it is not known whether its tax was declared there. If that return is filed, record the day on the GST screen; if not, file it first"
            )));
        };
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(OwnGstr3b::Unknown(u.reason)),
        };
        let pack = bundled_pack()?;
        let tables = |books: &Books| -> Result<Result<PeriodTables, String>, ApiError> {
            Ok(match period_tables(books, gstin, period, &pack)? {
                Outcome::Value(t) => Ok(t),
                Outcome::Unsupported(u) => Err(format!(
                    "what {what} had when it was filed cannot be worked out: {}",
                    u.reason
                )),
            })
        };
        let (now, then) = match (tables(books)?, tables(&books_at(books, log, late))?) {
            (Ok(now), Ok(then)) => (now, then),
            (Err(why), _) | (_, Err(why)) => return Ok(OwnGstr3b::Unknown(why)),
        };
        if early != late && tables(&books_at(books, log, early))?.as_ref() != Ok(&then) {
            return Ok(OwnGstr3b::Unknown(format!(
                "the books of the month changed on the day {what} was filed, and the day was recorded later, so it is not known whether the change was in it; enter table 3.1 on the portal by hand"
            )));
        }
        let since = filed
            .iter()
            .filter(|f| recorded_at(log, f).is_some_and(|seq| seq > late))
            .map(|f| f.amendments.clone())
            .collect();
        Ok(OwnGstr3b::Filed {
            tables: Box::new(then),
            small_now: now.small.into_iter().collect(),
            since,
        })
    }

    /// `tables` with the documents a return recorded by version 1.1.0 may hold already as issues.
    pub(crate) fn without_unsure(
        &self,
        filed: &[FiledGstr1],
        mut tables: AmendmentTables,
    ) -> Result<AmendmentTables, ApiError> {
        if tables.amendments.is_empty() || filed.iter().all(|f| f.tells_late) {
            return Ok(tables);
        }
        let unsure = unsure(&read_all(self.store())?, filed, &tables.amendments);
        let mut issues = Vec::new();
        let mut keep = |period: Period, voucher: VoucherId| {
            let reason = unsure.get(&voucher);
            issues.extend(reason.map(|reason| AmendmentIssue {
                period,
                voucher: Some(voucher),
                reason: reason.clone(),
            }));
            reason.is_none()
        };
        let found = &mut tables.amendments;
        found.late.retain(|l| keep(l.period, l.document.voucher));
        found
            .documents
            .retain(|d| keep(d.period, d.amended.voucher));
        tables.issues.extend(issues);
        Ok(tables)
    }

    /// The tables of a GSTR-1A of `gstin` for `period`: what the books now differ by from its
    /// GSTR-1 recorded as filed. `Unsupported` when that is not recorded, or GSTR-3B of the period is
    /// recorded as filed.
    ///
    /// # Errors
    /// As [`Api::gstr1_filed`] and [`Api::gstr1`].
    pub fn gstr1a_tables(
        &self,
        gstin: &Gstin,
        period: Period,
    ) -> Result<Outcome<AmendmentTables>, ApiError> {
        let filed = self.gstr1_filed(gstin)?;
        let Some(of) = filed.iter().find(|f| f.period == period) else {
            return Ok(Outcome::unsupported(
                "GSTR-1A",
                "GSTR-1 of the period is not recorded as filed, so there is nothing to compare the books with; record it when it is filed",
            ));
        };
        let facts = self.return_facts(gstin)?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let closed = facts.gstr3b_filed.get(&period.from()).copied();
        Ok(gstr1a_tables(books, &bundled_pack()?, of, closed)?)
    }
}

/// Whether `e` adds anything to table 3.1.
fn moves(e: &EarlierReturns) -> bool {
    e.outward != Amounts::default() || e.zero_rated != Amounts::default()
}

/// The first correction of `a`, in words that begin a sentence.
fn first_named(a: &Amendments) -> String {
    let documents = a.documents.iter().map(|d| &d.amended.number);
    let mut all = documents.chain(a.late.iter().map(|l| &l.document.number));
    all.next().map_or_else(
        || "Table 7 or 11 of an earlier month".to_owned(),
        |number| format!("Document {number}"),
    )
}

/// The day of `record` in India, where returns are filed by the day.
fn day_of(record: &AuditRecord) -> Date {
    record
        .meta
        .at
        .to_offset(time::macros::offset!(+5:30))
        .date()
}

/// The last record of the log that was in the books when GSTR-3B of `gstin` for `period` was filed,
/// at the earliest and at the latest; `None` when it is not recorded as filed. The two are one when
/// the day was recorded on that day, or nothing changed on it.
fn when_filed(log: &[AuditRecord], gstin: &Gstin, period: Period) -> Option<(EventSeq, EventSeq)> {
    let (mark, day) = log.iter().rev().find_map(|r| {
        let Event::Gstr3bFiled {
            gstin: of,
            period_start,
            filed_on,
        } = &r.event
        else {
            return None;
        };
        let its = *period_start == period.from() && same_gstin(of, gstin.as_str());
        its.then_some((r, *filed_on))
    })?;
    if day_of(mark) <= day {
        return Some((mark.seq, mark.seq));
    }
    let last = |on: &dyn Fn(Date) -> bool| {
        log.iter()
            .rev()
            .find(|r| on(day_of(r)))
            .map_or(EventSeq(0), |r| r.seq)
    };
    Some((last(&|d| d < day), last(&|d| d <= day)))
}

/// `books` with every change to a voucher, ledger or stock item after the record `seq` undone.
fn books_at(books: &Books, log: &[AuditRecord], seq: EventSeq) -> Books {
    let mut then = books.clone();
    for record in log.iter().rev().take_while(|r| r.seq > seq) {
        if let Event::VoucherPosted(v) = &record.event {
            then.vouchers.remove(&v.id);
        } else if let Event::VoucherAltered { before, .. }
        | Event::VoucherCancelled { before }
        | Event::VoucherDeleted { before } = &record.event
        {
            then.vouchers.insert(before.id, before.clone());
        } else if let Event::MasterAltered { before, .. } | Event::MasterDeleted(before) =
            &record.event
        {
            if let MasterSnapshot::Ledger(l) = before {
                then.masters.ledgers.insert(l.id, l.clone());
            } else if let MasterSnapshot::StockItem(i) = before {
                then.masters.stock_items.insert(i.id, i.clone());
            }
        }
    }
    then
}

/// The record of the log that keeps `f`.
fn recorded_at(log: &[AuditRecord], f: &FiledGstr1) -> Option<EventSeq> {
    let of = filed_key(&f.gstin, f.period);
    log.iter()
        .rev()
        .find(|r| {
            matches!(&r.event, Event::SettingChanged { key, after, .. }
                if *key == of && !after.is_empty())
        })
        .map(|r| r.seq)
}

/// The late documents of `found`, and those with another recipient, that a return of `filed` later
/// than their own may hold although its record does not say so: version 1.1.0 told the user to add
/// them by hand and kept no list. Each with what to do.
fn unsure(
    log: &[AuditRecord],
    filed: &[FiledGstr1],
    found: &Amendments,
) -> BTreeMap<VoucherId, String> {
    let recipients = found
        .documents
        .iter()
        .filter(|d| d.filed.recipient != d.amended.recipient)
        .map(|d| (d.period, &d.amended));
    let late = found.late.iter().map(|l| (l.period, &l.document));
    let mut out = BTreeMap::new();
    for (period, document) in late.chain(recipients) {
        // The last change of the document that a silent return can have taken.
        let silent = filed
            .iter()
            .filter(|f| !f.tells_late && f.period > period)
            .find(|f| {
                let since = filed
                    .iter()
                    .find(|p| p.period == period)
                    .and_then(|p| recorded_at(log, p))
                    .unwrap_or(EventSeq(0));
                recorded_at(log, f).is_some_and(|until| {
                    log.iter()
                        .filter(|r| r.seq > since && r.seq < until)
                        .any(|r| touches(&r.event, document.voucher))
                })
            });
        if let Some(f) = silent {
            out.insert(
                document.voucher,
                format!(
                    "document {} belongs to {} to {}, and an earlier version of the program had it added by hand to a later GSTR-1. The record of GSTR-1 of {} to {} was made by that version and does not say whether it has the document. Withdraw that record (ledgerly gstr1-filed withdraw) and record the return again, before entering anything else: say that the amendments were filed in it if you added the document there, and that they were not if you did not",
                    document.number,
                    period.from(),
                    period.to(),
                    f.period.from(),
                    f.period.to()
                ),
            );
        }
    }
    out
}

/// Whether `event` changes the voucher `id`.
fn touches(event: &Event, id: VoucherId) -> bool {
    if let Event::VoucherPosted(after) | Event::VoucherAltered { after, .. } = event {
        after.id == id
    } else if let Event::VoucherCancelled { before } | Event::VoucherDeleted { before } = event {
        before.id == id
    } else {
        false
    }
}

impl Gstr1Return {
    /// As [`Gstr1Return::taxable_vs_gstr3b`], leaving out of GSTR-3B what `earlier` returns added to
    /// it: this return's own tables hold the documents of its period only.
    ///
    /// # Errors
    /// As [`Gstr1Return::taxable_vs_gstr3b`], and [`ApiError::Gst`] on overflow.
    pub fn taxable_vs_gstr3b_of_period(
        &self,
        working: &Gstr3bWorking,
        earlier: &EarlierReturns,
    ) -> Result<Outcome<TaxableAgreement>, ApiError> {
        let mut own = working.clone();
        own.outward_taxable_value = outward_value_of_period(working, earlier)?;
        Ok(self
            .taxable_vs_gstr3b(&own)
            .map_err(ledgerly_gst::GstError::from)?)
    }
}
