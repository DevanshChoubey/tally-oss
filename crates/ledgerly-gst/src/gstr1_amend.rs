//! GSTR-1 amendment tables 9A, 9C, 10 and 11(II), worked out from what was filed (round s110).
//!
//! # What this does
//!
//! A return, once filed, is kept as a [`FiledGstr1`]: its documents and rows, each document with
//! its voucher. [`amendment_tables`] builds the same tables from the books as they are now, for
//! every filed period before the return being prepared, and lists what differs: the amendment
//! tables of that return. A filed return's own amendments are kept with it, so a correction already
//! filed is not reported a second time.
//!
//! # Sources (each opened and read 2026-12-21)
//!
//! UG is the GSTR-1 user guide
//! (<https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm>),
//! OT the offline tool's guide (<https://tutorial.gst.gov.in/downloads/invoiceuploadofflineutility.pdf>),
//! whose sample sheets put each column under "Original details" or "Revised details".
//!
//! * **The tables.** Table 9: "Amendments to taxable outward supply details furnished in returns for
//!   earlier tax periods in Table 4, 5 and 6"; Table 10: "Amendments to taxable outward supplies to
//!   unregistered persons furnished in Returns for earlier tax periods in Table 7"; Table 11 Part
//!   II: Table 11(I) of earlier periods, "by furnishing revised information" (GST Council flyer,
//!   chapter 33,
//!   <https://gstcouncil.gov.in/sites/default/files/e-version-gst-flyers/51_GST_Flyer_Chapter33.pdf>).
//!   UG has the tiles 9A (B2B, B2C large, exports), 9C (notes), 10, 11A and 11B, and none for
//!   Table 8.
//! * **Documents.** UG steps 13 to 17: a document is found by financial year and number, takes a
//!   revised number and date, and "Make amendments to the details as required"; for a large B2C
//!   invoice "You cannot amend the POS of the invoice furnished earlier". OT: "GSTIN/UIN of
//!   Recipient field of B2BA is non-amendable", "Export Type field of EXPA is non-amendable"; the
//!   place of supply, reverse charge and invoice or note supply type are under "Revised details" for
//!   B2BA and CDNRA, and so is the place for CDNURA, whose "UR Type" is under "Original details".
//! * **Another recipient** (round s111). Table 9 of FORM GSTR-1 has a GSTIN under "Details of original
//!   document" and one under "Revised details of document"
//!   (<https://cbic-gst.gov.in/pdf/CGST-Rules-2017-Part-B-Forms.pdf>, read 2026-12-25), UG step 13 has
//!   a "Recipient GSTIN/UIN field" on the amended invoice, and the GSTR-1A FAQ
//!   (<https://tutorial.gst.gov.in/downloads/news/creative_faqs_on_gstr1a_fo_cr25785.pdf>, read
//!   2026-12-25) says a recipient's GSTIN is amended "only through GSTR 1 of the following tax
//!   periods". Only OT, the tool's own guide, says the field is fixed, so the amendment is listed
//!   and a note says to enter it on the portal.
//! * **Table 10.** UG step 18: found by year, month and original place, and a place not declared
//!   before is added with "ADD POS". "Complete details of B2C (Others) can be amended only once"
//!   (<https://tutorial.gst.gov.in/contextualhelp/Einv/B2CSA.htm>). To move a filed place, UG step
//!   22.15 says "as per the existing implementation ... search the POS and save 0 values. Then ...
//!   save the new POS". It says so of Table 15A's rows by place, which are found and added the
//!   same way; so a Table 10 rate with nothing left is listed with nil amounts.
//! * **Table 11(II).** UG steps 19 and 20: found by year, period and place; "You cannot amend the
//!   Advance Tax Place of Supply ... field/s of the line items furnished earlier".
//! * **Tax.** "You have to pay the tax in this tax period only on the differential liability" (UG):
//!   [`AmendmentTables::differential`]. Table 12 takes "only the differential amount" of an
//!   invoice amended in 9A or 9C (UG, Note 9).
//! * **Time limit.** CGST Act s.37(3), first proviso: no rectification "after furnishing of the
//!   return under section 39 for the month of September following the end of the financial year to
//!   which such details pertain, or furnishing of the relevant annual return, whichever is earlier"
//!   (<https://cbic-gst.gov.in/pdf/CGST-Act-2017-amended-01012022.pdf>), in which the Finance Act
//!   2022, section 103(c)(ii), put "the thirtieth day of November"
//!   (<https://gstcouncil.gov.in/sites/default/files/2024-04/finance_act_of_2022.pdf>). The portal's
//!   FAQ 11: "for FY 2022-23, cut-off date for amendment or for adding any missed invoice of FY
//!   2022-23 is 30-Nov-2023" (<https://tutorial.gst.gov.in/userguide/returns/GSTR_1.htm>). The
//!   notification that brings that section into force could not be opened, so a return filed before
//!   1 October 2022, the date secondary sources give, is refused. A return cannot be furnished
//!   before its period ends, so the day tested is the later of the day given and the day after the
//!   period.
//!
//! # What is refused, one [`AmendmentIssue`] each
//!
//! * by those sources: another place of supply on a large invoice or an advance, another export
//!   type, a second amendment of one period's Table 7, a change in Table 8, one past the time limit;
//! * because no source read says how the portal takes it: a document deleted, cancelled or moved
//!   to another table or period; an advance row with nothing left; a further amendment of a
//!   document whose number or date an earlier amendment changed (which number finds it is not
//!   said); a change in Table 14 (its own amendment table is 14A). When Table 14 differs, or a filed
//!   document is now in Table 7, the rows it would misstate are held back too.
//!
//! # Documents left out of a filed return (round s111)
//!
//! A document of a filed period that was not in the return is no amendment: it is reported in the
//! ordinary table of a later return ([`Amendments::late`]), within the time limit above: the
//! portal's FAQ 11 gives one "cut-off date for amendment or for adding any missed invoice". Its
//! whole tax is part of the change ([`AmendmentTables::differential`]). Once recorded in the return
//! it went in, it counts as filed in its own period and can be amended like the others. A small
//! consumer sale left out is a change of its row of Table 7, so it is in Table 10.
//!
//! [`crate::gstr3b_amend`] adds the change to GSTR-3B, and [`crate::gstr1a_tables`] compares for a
//! GSTR-1A. Not here: the file's keys, which no source settles for all of these tables.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, FinancialYear, Gstin, Outcome, Period, Rate, StateCode, VoucherId};
use ledgerly_model::{Books, VoucherStatus};
use serde::{Deserialize, Serialize};

use crate::GstError;
pub use crate::gstr1::filed::{
    Amounts, DocumentKind, DocumentTable, FiledDocument, FiledRow, FixedRow, NoteSide,
    PeriodTables, RateAmounts, RowTable, period_tables,
};
use crate::pack::RulePack;
use crate::voucher_label::voucher_name;

/// The day "the thirtieth day of November" came into section 37(3) (notification
/// 18/2022-Central Tax).
const NOVEMBER_LIMIT_FROM: Date = time::macros::date!(2022 - 10 - 01);

/// A GSTR-1 as it was filed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiledGstr1 {
    /// The registration.
    pub gstin: Gstin,
    /// The return period.
    pub period: Period,
    /// The day it was filed, as the user states it.
    pub filed_on: Date,
    /// The day this record was made. The tables are the books' of that day.
    pub recorded_on: Date,
    /// The tables filed.
    pub tables: PeriodTables,
    /// The amendments of earlier periods filed in it.
    #[serde(default)]
    pub amendments: Amendments,
    /// Whether [`Amendments::late`] says which left-out documents went in this return. Version
    /// 1.1.0 kept no such list, so without this mark an empty one tells nothing (round s111).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tells_late: bool,
}

/// The rows of the amendment tables.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Amendments {
    /// Tables 9A and 9C.
    pub documents: Vec<AmendedDocument>,
    /// Tables 10 and 11(II).
    pub rows: Vec<AmendedPlace>,
    /// Documents of a filed period that were not in its return, for the ordinary tables (4, 5, 6
    /// and 9B) of this one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub late: Vec<LateDocument>,
}

/// A document reported in a later return than that of its period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LateDocument {
    /// The filed period it belongs to.
    pub period: Period,
    /// The document.
    pub document: FiledDocument,
}

impl LateDocument {
    /// The ordinary table it goes in.
    #[must_use]
    pub fn table(&self) -> &'static str {
        match self.document.table {
            DocumentTable::B2b => match self.document.kind {
                DocumentKind::SezWithPayment | DocumentKind::SezWithoutPayment => "6B",
                DocumentKind::DeemedExport => "6C",
                DocumentKind::Regular
                | DocumentKind::B2cLarge
                | DocumentKind::ExportWithPayment
                | DocumentKind::ExportWithoutPayment => "4",
            },
            DocumentTable::B2cl => "5",
            DocumentTable::Export => "6A",
            DocumentTable::NoteRegistered | DocumentTable::NoteUnregistered => "9B",
        }
    }
}

impl Amendments {
    /// `true` when there is none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.documents.is_empty() && self.rows.is_empty() && self.late.is_empty()
    }
}

/// One document of Table 9A or 9C.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AmendedDocument {
    /// The period it was filed in.
    pub period: Period,
    /// The document as last filed; its number and date are the original ones to enter.
    pub filed: FiledDocument,
    /// The document as it is now.
    pub amended: FiledDocument,
}

impl AmendedDocument {
    /// The table it goes in: `9A` for an invoice, `9C` for a note.
    #[must_use]
    pub fn table(&self) -> &'static str {
        match self.filed.table {
            DocumentTable::B2b | DocumentTable::B2cl | DocumentTable::Export => "9A",
            DocumentTable::NoteRegistered | DocumentTable::NoteUnregistered => "9C",
        }
    }
}

/// One place of supply of Table 10 or 11(II), with all its rates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AmendedPlace {
    /// The period it was filed in.
    pub period: Period,
    /// The table it was filed in.
    pub table: RowTable,
    /// The place of supply.
    pub place: StateCode,
    /// Inter-State supply.
    pub inter: bool,
    /// The rates as last filed; empty for a place that was not declared.
    pub filed: Vec<RateAmounts>,
    /// The rates as they are now.
    pub amended: Vec<RateAmounts>,
}

impl AmendedPlace {
    /// The table it goes in.
    #[must_use]
    pub fn table_code(&self) -> &'static str {
        match self.table {
            RowTable::SmallConsumers => "10",
            RowTable::AdvancesReceived => "11(II) 11A",
            RowTable::AdvancesAdjusted => "11(II) 11B",
        }
    }
}

/// A difference that is not in the amendment tables, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmendmentIssue {
    /// The filed period it is about.
    pub period: Period,
    /// The voucher, when it is about one.
    pub voucher: Option<VoucherId>,
    /// What differs, why it is not in the tables and what to do.
    pub reason: String,
}

/// The amendment tables of one return.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AmendmentTables {
    /// The rows to report.
    pub amendments: Amendments,
    /// The differences that are not in the rows. While there are any, not everything that differs
    /// from what was filed is corrected.
    pub issues: Vec<AmendmentIssue>,
    /// The filed periods that were compared, oldest first.
    pub compared: Vec<Period>,
    /// What the user must know about the comparison.
    pub notes: Vec<String>,
}

impl AmendmentTables {
    /// The change in value and tax the rows make: as amended less as filed. A credit note and an
    /// advance adjusted count the other way. A supply on which the recipient pays the tax is not
    /// the supplier's liability and is left out.
    ///
    /// # Errors
    /// [`GstError::Money`] on overflow.
    pub fn differential(&self) -> Result<Amounts, GstError> {
        let mut sum = Amounts::default();
        for d in &self.amendments.documents {
            sum = sum.plus(document_liability(&d.amended)?)?;
            sum = sum.minus(document_liability(&d.filed)?)?;
        }
        for l in &self.amendments.late {
            sum = sum.plus(document_liability(&l.document)?)?;
        }
        for r in &self.amendments.rows {
            let (now, before) = (total(&r.amended)?, total(&r.filed)?);
            sum = match r.table {
                RowTable::SmallConsumers | RowTable::AdvancesReceived => {
                    sum.plus(now)?.minus(before)?
                }
                RowTable::AdvancesAdjusted => sum.minus(now)?.plus(before)?,
            };
        }
        Ok(sum)
    }
}

pub(crate) fn total(lines: &[RateAmounts]) -> Result<Amounts, GstError> {
    lines
        .iter()
        .try_fold(Amounts::default(), |sum, l| sum.plus(l.amounts))
}

pub(crate) fn document_liability(d: &FiledDocument) -> Result<Amounts, GstError> {
    if d.reverse_charge {
        return Ok(Amounts::default());
    }
    let amounts = d.total()?;
    match d.note {
        Some(NoteSide::Credit) => Amounts::default().minus(amounts),
        Some(NoteSide::Debit) | None => Ok(amounts),
    }
}

/// What [`amendment_tables`] works from besides the books and the rule pack.
#[derive(Debug, Clone, Copy)]
pub struct AmendmentRequest<'a> {
    /// The registration.
    pub gstin: &'a Gstin,
    /// The period of the return the amendments go in.
    pub period: Period,
    /// The day that return is, or will be, filed.
    pub on: Date,
    /// The returns recorded as filed, in any order. Those of another registration are ignored.
    pub filed: &'a [FiledGstr1],
    /// The day the annual return was filed, by the calendar year the financial year starts in.
    pub annual: &'a BTreeMap<i32, Date>,
}

/// The last day on which details of `period` can be corrected: 30 November after the end of its
/// financial year, or the day the annual return was filed when that is earlier.
///
/// # Errors
/// [`GstError::Period`] at the edges of the calendar.
pub fn last_day_to_amend(period: Period, annual_filed_on: Option<Date>) -> Result<Date, GstError> {
    let end = FinancialYear::containing(period.from())?.end()?;
    let november = Date::from_calendar_date(end.year(), time::Month::November, 30)
        .map_err(|_| ledgerly_core::PeriodError::OutOfRange)?;
    Ok(annual_filed_on.map_or(november, |day| day.min(november)))
}

/// The amendment tables of the return for `ask.period`, from the returns filed before it.
/// `Unsupported` when that return, or one after it, is recorded as filed, and for a return filed
/// before 1 October 2022 (section 37(3) had another time limit).
///
/// # Errors
/// * [`GstError::NotFound`], [`GstError::Pack`] and [`GstError::Money`] as
///   [`crate::gstr1::build_gstr1`].
pub fn amendment_tables(
    books: &Books,
    pack: &RulePack,
    ask: AmendmentRequest<'_>,
) -> Result<Outcome<AmendmentTables>, GstError> {
    let mut filed: Vec<&FiledGstr1> = ask.filed.iter().filter(|f| f.gstin == *ask.gstin).collect();
    filed.sort_by_key(|f| f.period);
    if let Some(f) = filed.iter().find(|f| f.period.to() >= ask.period.from()) {
        return Ok(Outcome::unsupported(
            "GSTR-1 amendment tables",
            format!(
                "GSTR-1 of {} to {} is recorded as filed; amendments go in a return after the last one filed",
                f.period.from(),
                f.period.to()
            ),
        ));
    }
    let day = ask
        .period
        .to()
        .next_day()
        .map_or(ask.on, |first| first.max(ask.on));
    if day < NOVEMBER_LIMIT_FROM {
        return Ok(Outcome::unsupported(
            "GSTR-1 amendment tables",
            "for a return filed before 1 October 2022 section 37(3) had another time limit, which is not built",
        ));
    }
    let mut out = AmendmentTables::default();
    for (i, f) in filed.iter().enumerate() {
        out.compared.push(f.period);
        if f.recorded_on > f.filed_on {
            out.notes.push(format!(
                "GSTR-1 of {} to {} was filed on {} and recorded on {}: what the books changed between the two days is taken as filed.",
                f.period.from(), f.period.to(), f.filed_on, f.recorded_on
            ));
        }
        let last = LastFiled::of(f, filed.get(i.saturating_add(1)..).unwrap_or_default());
        let found = compare(books, pack, ask.gstin, f.period, &last)?;
        if found.amendments.is_empty() && found.issues.is_empty() {
            continue;
        }
        let year = FinancialYear::containing(f.period.from())?;
        let annual = ask.annual.get(&year.start.year()).copied();
        let limit = last_day_to_amend(f.period, annual)?;
        if day > limit {
            out.issues.push(AmendmentIssue {
                period: f.period,
                voucher: None,
                reason: format!(
                    "the books differ from what was filed, but the details of {} could be corrected only until {limit} (CGST Act section 37(3): 30 November after the year, or the annual return if earlier)",
                    year.label()
                ),
            });
            continue;
        }
        if annual.is_none() {
            let note = format!(
                "The annual return of {} is not recorded as filed. If it was filed, details of that year can no longer be corrected.",
                year.label()
            );
            if !out.notes.contains(&note) {
                out.notes.push(note);
            }
        }
        out.amendments.documents.extend(found.amendments.documents);
        out.amendments.rows.extend(found.amendments.rows);
        out.amendments.late.extend(found.amendments.late);
        out.issues.extend(found.issues);
    }
    add_notes(&mut out);
    Ok(Outcome::Value(out))
}

/// What the user must know about the rows of `out`.
fn add_notes(out: &mut AmendmentTables) {
    let another = |d: &AmendedDocument| d.filed.recipient != d.amended.recipient;
    if out.amendments.documents.iter().any(another) {
        out.notes.push(
            "An amended document names another recipient: enter it on the portal, as the offline tool keeps the recipient's GSTIN fixed.".to_owned(),
        );
    }
    if !out.amendments.late.is_empty() {
        out.notes.push(
            "A document marked late was left out of the return of its period: add it to its ordinary table of this GSTR-1, and to Tables 12 and 13. The tables worked out by date do not have it.".to_owned(),
        );
    }
    if !out.amendments.documents.is_empty() {
        out.notes.push(
            "Table 12 of this return also takes the difference of each invoice and note amended in 9A and 9C; the Table 12 shown does not have it.".to_owned(),
        );
    }
    if !out.amendments.is_empty() {
        out.notes.push(
            "The change in tax these rows make goes in table 3.1 of the GSTR-3B of the same period, less what the GSTR-3B of the documents' own month already had (CGST Act section 37(3): the tax is paid \"in case there is a short payment\").".to_owned(),
        );
    }
}

/// A place of supply of a total table: table, place, inter-State.
type PlaceKey = (RowTable, StateCode, bool);

/// The rates of each place.
type Places = BTreeMap<PlaceKey, Vec<RateAmounts>>;

fn places(rows: &[FiledRow]) -> Places {
    let mut map = Places::new();
    for r in rows {
        map.entry((r.table, r.place, r.inter))
            .or_default()
            .push(r.line);
    }
    map
}

/// A filed period with the amendments of it that later returns made.
pub(crate) struct LastFiled<'a> {
    base: &'a PeriodTables,
    documents: BTreeMap<VoucherId, FiledDocument>,
    /// Documents whose number or date an amendment changed.
    renamed: BTreeSet<VoucherId>,
    places: Places,
    /// Table 7 of the period was amended.
    small_amended: bool,
}

impl<'a> LastFiled<'a> {
    pub(crate) fn of(filed: &'a FiledGstr1, later: &[&FiledGstr1]) -> Self {
        let mut state = LastFiled {
            base: &filed.tables,
            documents: filed
                .tables
                .documents
                .iter()
                .map(|d| (d.voucher, d.clone()))
                .collect(),
            renamed: BTreeSet::new(),
            places: places(&filed.tables.rows),
            small_amended: false,
        };
        for amendments in later.iter().map(|f| &f.amendments) {
            for d in amendments
                .documents
                .iter()
                .filter(|d| d.period == filed.period)
            {
                if d.filed.number != d.amended.number || d.filed.date != d.amended.date {
                    state.renamed.insert(d.amended.voucher);
                }
                state.documents.insert(d.amended.voucher, d.amended.clone());
            }
            for l in amendments.late.iter().filter(|l| l.period == filed.period) {
                state
                    .documents
                    .insert(l.document.voucher, l.document.clone());
            }
            for r in amendments.rows.iter().filter(|r| r.period == filed.period) {
                state.small_amended |= r.table == RowTable::SmallConsumers;
                state
                    .places
                    .insert((r.table, r.place, r.inter), r.amended.clone());
            }
        }
        state
    }
}

/// The issue of a change in Table 8.
pub(crate) const NIL_DIFFERS: &str = "Table 8 (nil-rated, exempt and non-GST supplies) differs from what was filed, and GSTR-1 has no table to amend it";

/// What one period's comparison found.
pub(crate) struct Found {
    period: Period,
    pub(crate) amendments: Amendments,
    pub(crate) issues: Vec<AmendmentIssue>,
}

impl Found {
    fn issue(&mut self, voucher: Option<VoucherId>, reason: String) {
        self.issues.push(AmendmentIssue {
            period: self.period,
            voucher,
            reason,
        });
    }
}

pub(crate) fn compare(
    books: &Books,
    pack: &RulePack,
    gstin: &Gstin,
    period: Period,
    last: &LastFiled<'_>,
) -> Result<Found, GstError> {
    let mut found = Found {
        period,
        amendments: Amendments::default(),
        issues: Vec::new(),
    };
    let now = match period_tables(books, gstin, period, pack)? {
        Outcome::Value(t) => t,
        Outcome::Unsupported(u) => {
            found.issue(
                None,
                format!(
                    "the period cannot be compared with what was filed: {}",
                    u.reason
                ),
            );
            return Ok(found);
        }
    };
    if now.ecommerce != last.base.ecommerce {
        found.issue(
            None,
            "sales through an e-commerce operator (Table 14) differ from what was filed; Table 14A is not worked out, so nothing of this period is listed: correct it on the portal".to_owned(),
        );
        return Ok(found);
    }
    if now.nil != last.base.nil {
        found.issue(None, NIL_DIFFERS.to_owned());
    }
    let moved_to_small = compare_documents(books, gstin, last, &now, &mut found);
    compare_places(last, &now, moved_to_small, &mut found);
    Ok(found)
}

/// Tables 9A and 9C. `true` when a filed document is now in Table 7.
fn compare_documents(
    books: &Books,
    gstin: &Gstin,
    last: &LastFiled<'_>,
    now: &PeriodTables,
    found: &mut Found,
) -> bool {
    let mut moved = false;
    let current: BTreeMap<VoucherId, &FiledDocument> =
        now.documents.iter().map(|d| (d.voucher, d)).collect();
    for (id, filed) in &last.documents {
        let Some(is_now) = current.get(id).copied() else {
            let small = now.small.contains(id);
            moved |= small;
            found.issue(Some(*id), gone(books, gstin, filed, found.period, small));
            continue;
        };
        if is_now == filed {
            continue;
        }
        if let Some(why) = locked(filed, is_now) {
            found.issue(Some(*id), format!("{} {why}", name(filed)));
        } else if last.renamed.contains(id) {
            found.issue(
                Some(*id),
                format!(
                    "{} was already amended with another number or date; no source read says which of them finds it again, so correct it on the portal",
                    name(filed)
                ),
            );
        } else {
            found.amendments.documents.push(AmendedDocument {
                period: found.period,
                filed: filed.clone(),
                amended: is_now.clone(),
            });
        }
    }
    for d in now
        .documents
        .iter()
        .filter(|d| !last.documents.contains_key(&d.voucher))
    {
        if last.base.small.contains(&d.voucher) {
            found.issue(
                Some(d.voucher),
                format!(
                    "{} was filed in the totals of Table 7 and is now a document of its own: it was not filed as one, so it is not an amendment. {ADD_BY_HAND}",
                    name(d)
                ),
            );
        } else {
            found.amendments.late.push(LateDocument {
                period: found.period,
                document: d.clone(),
            });
        }
    }
    moved
}

/// What to do with a document of a filed period that was not filed. GSTR-1 and GSTR-3B are worked
/// out by the document's date, so no later return has it on its own.
const ADD_BY_HAND: &str = "The returns worked out here go by its date, so no later one has it: add it by hand in its ordinary table of this GSTR-1, and its tax in GSTR-3B";

fn name(d: &FiledDocument) -> String {
    let what = match d.note {
        None => "invoice",
        Some(NoteSide::Credit) => "credit note",
        Some(NoteSide::Debit) => "debit note",
    };
    format!("{what} {} dated {}", d.number, d.date)
}

/// Why a filed document that is no longer a document of the period cannot be amended.
fn gone(
    books: &Books,
    gstin: &Gstin,
    filed: &FiledDocument,
    period: Period,
    small: bool,
) -> String {
    let how = match books.vouchers.get(&filed.voucher) {
        None => "is no longer in the books".to_owned(),
        Some(v) if v.status == VoucherStatus::Cancelled => "is cancelled in the books".to_owned(),
        Some(v) if v.status == VoucherStatus::Optional => {
            "is marked optional, so the books leave it out".to_owned()
        }
        Some(v)
            if v.rare
                .gst_registration
                .as_ref()
                .is_some_and(|held| held != gstin) =>
        {
            "now records another GSTIN of the company".to_owned()
        }
        Some(v) if !small && !period.contains(crate::gstr1::reported_on(v)) => format!(
            "is of {} in the books now, so the return of that period reports it a second time: put its date back",
            crate::gstr1::reported_on(v)
        ),
        Some(_) if small => {
            "now belongs in the totals of Table 7, so Table 10 is held back too".to_owned()
        }
        Some(_) => format!(
            "is no longer a document of this return ({} now belongs elsewhere)",
            voucher_name(books, filed.voucher)
        ),
    };
    format!(
        "{} was filed and {how}; no source read says how the portal takes that back, so correct it on the portal or raise a credit note",
        name(filed)
    )
}

/// Why `now` cannot replace `filed` in an amendment table, if it cannot.
fn locked(filed: &FiledDocument, now: &FiledDocument) -> Option<&'static str> {
    if filed.table != now.table || filed.note != now.note {
        return Some(
            "now belongs in another table; no source read lets an amendment move it, so correct it on the portal",
        );
    }
    match filed.table {
        DocumentTable::B2b | DocumentTable::NoteRegistered => None,
        DocumentTable::B2cl => (filed.place != now.place)
            .then_some("has another place of supply, which the portal does not let be amended"),
        DocumentTable::Export | DocumentTable::NoteUnregistered => (filed.kind != now.kind)
            .then_some(
                "is another type (large consumer invoice, export with or without payment of tax), which the portal does not let be amended",
            ),
    }
}

/// Tables 10 and 11(II).
fn compare_places(
    last: &LastFiled<'_>,
    now: &PeriodTables,
    moved_to_small: bool,
    found: &mut Found,
) {
    let current = places(&now.rows);
    let keys: BTreeSet<PlaceKey> = last.places.keys().chain(current.keys()).copied().collect();
    let mut small_told = false;
    for key in keys {
        let (table, place, inter) = key;
        let filed = last.places.get(&key).cloned().unwrap_or_default();
        let mut amended = current.get(&key).cloned().unwrap_or_default();
        // Before comparing: a rate already amended to nil has nothing in the books either.
        if table == RowTable::SmallConsumers {
            add_nil_rates(&filed, &mut amended);
        }
        if filed == amended {
            continue;
        }
        if table == RowTable::SmallConsumers && (moved_to_small || last.small_amended) {
            if !small_told && last.small_amended {
                found.issue(
                    None,
                    "Table 7 of this period differs from what was last filed, but it was amended once already and the portal takes only one amendment of it".to_owned(),
                );
            }
            small_told = true;
            continue;
        }
        if let Some(why) = place_refused(table, &filed, &amended) {
            found.issue(
                None,
                format!(
                    "Table {}, {} ({}): {why}",
                    from_table(table),
                    place.name(),
                    place.get()
                ),
            );
            continue;
        }
        found.amendments.rows.push(AmendedPlace {
            period: found.period,
            table,
            place,
            inter,
            filed,
            amended,
        });
    }
}

/// Adds, with nil amounts, each filed rate that has nothing left ("search the POS and save 0
/// values").
fn add_nil_rates(filed: &[RateAmounts], amended: &mut Vec<RateAmounts>) {
    for f in filed {
        if !amended.iter().any(|a| a.rate == f.rate) {
            amended.push(RateAmounts {
                rate: f.rate,
                amounts: Amounts::default(),
            });
        }
    }
    amended.sort_by_key(|a| a.rate.0);
}

const fn from_table(table: RowTable) -> &'static str {
    match table {
        RowTable::SmallConsumers => "7",
        RowTable::AdvancesReceived => "11A",
        RowTable::AdvancesAdjusted => "11B",
    }
}

fn place_refused(
    table: RowTable,
    filed: &[RateAmounts],
    amended: &[RateAmounts],
) -> Option<String> {
    let adds_place = match table {
        RowTable::SmallConsumers => true,
        RowTable::AdvancesReceived | RowTable::AdvancesAdjusted => false,
    };
    if filed.is_empty() && !adds_place {
        return Some(
            "advances are now at a place of supply that was not filed, and the portal does not let the place be amended".to_owned(),
        );
    }
    let lost: Vec<String> = filed
        .iter()
        .filter(|f| !amended.iter().any(|a| a.rate == f.rate))
        .map(|f| rate_text(f.rate))
        .collect();
    (!lost.is_empty()).then(|| {
        format!(
            "the filed row at {} has nothing left in the books; no source read says how the portal takes a row to nil, so correct it on the portal",
            lost.join(" and ")
        )
    })
}

fn rate_text(rate: Rate) -> String {
    format!("{}%", rate.0.normalize())
}
