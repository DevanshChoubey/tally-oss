//! GSTR-9 (annual return) Part II, tables 4 and 5, and table 17, worked out from the books.
//!
//! # Sources
//!
//! * FORM GSTR-9 as substituted by Notification 74/2018-Central Tax (31 Dec 2018,
//!   taxinformation.cbic.gov.in, read 2026-11-29): Pt. II rows 4A-4N and 5A-5N, table 17, and the
//!   instructions to tables 4 and 5 ("Table 5, Table 7 ... of FORM GSTR-1 may be used" and so on).
//! * Notification 12/2024-Central Tax para 39 (10 Jul 2024, read 2026-11-29): rows 4G1 and 5C1
//!   inserted, 4H becomes "Sub-total (A to G1 above)" and 5N "(4N + 5M - 4G - 4G1 above)".
//! * The amending notifications 56/2019, 79/2020, 30/2021, 14/2022, 22/2022, 38/2023, 20/2024,
//!   13/2025 and 05/2026 (paras 56-57) were read for FORM GSTR-9 (read 2026-11-29): none of them
//!   changes a Pt. II row or table 17 after 12/2024. 79/2020 adds instruction 2A: tables 4 to 7
//!   report the values of the financial year only.
//!
//! # How the rows are filled
//!
//! Every month of the year is built with [`build_gstr1_with_documents`] and its figures are added up:
//!
//! * 4A: GSTR-1 tables 5 and 7 (B2CL invoices and B2CS rows) net of the notes on B2CL invoices,
//!   as the 4A instruction says ("net of credit notes or debit notes").
//! * 4B: table 4 invoices of type regular, not under reverse charge. 4C: table 6A exports with
//!   payment. 4D: table 4 SEZ invoices with payment. 4E: table 4 deemed exports.
//! * 4F: nil. A month that has advances received (Tables 11A and 11B) refuses the whole working,
//!   so a year whose months are complete holds none.
//! * 4G: GSTR-3B table 3.1(d) of each month (the 4G instruction names it).
//! * 4G1: what an e-commerce operator reports of the supplies made through it on which it pays the
//!   tax ("[E-commerce operator to report]"; its instruction names Table 15). Nil when the company
//!   has recorded that it is not such an operator ([`ReturnFacts::pays_as_operator`]).
//! * 5C1: Table 14(b) of each month, the sales on which the operator pays the tax under s.9(5),
//!   net of the credit notes on them ("[Supplier to report]"; its instruction: "Table 14(b) and
//!   14A(b) of FORM GSTR-1 may be referred"). Those notes are in no other row (round s110; both
//!   instructions are in para 39(B) of notification 12/2024, read again 2026-12-21,
//!   <https://gstcouncil.gov.in/sites/default/files/2024-09/central-tax-12-2024-11072024.pdf>).
//! * 4I and 4J: table 9B credit and debit notes on 4B to 4E. 5H and 5I: those on 5A to 5C.
//! * 5A: exports without payment. 5B: SEZ invoices without payment. 5C: table 4 invoices under
//!   reverse charge. 5D, 5E and 5F: table 8 exempt, nil-rated and non-GST values.
//! * Table 17: the table 12 rows of the months, added up by HSN, unit and rate (its instruction:
//!   "Table 12 of FORM GSTR-1 may be used").
//!
//! # What is `Unsupported`
//!
//! * The whole working: a year that has not ended, books that begin after the year's start, a
//!   year that does not start on 1 April, and a month with a voucher GSTR-1 cannot place
//!   (needs correction, or the books disagree with themselves). A partial year is never added up.
//! * 4G1 when the company has not said whether it pays tax as an operator under s.9(5), or has
//!   said that it does: Table 15 is not worked out.
//! * 5C1 when a month's Table 14(b) is short: a debit note is on such a sale, or, before
//!   September 2024, its credit notes are more than its sales. The voucher is named.
//! * 4K, 4L, 5J and 5K: amendments are corrections to returns already filed, and the books keep
//!   no record of what was filed. So 4M, 4N, 5L, 5M and 5N are not worked out either, and the
//!   amended figures are where the books hold them, in 4A to 5F.
//! * 4H and 5G when a row they add up is `Unsupported`.
//! * Table 17 when a voucher of the year is short of an HSN or unit quantity code.

use std::collections::BTreeMap;

use ledgerly_core::{
    Date, Decimal, FinancialYear, Gstin, Hsn, Outcome, Paise, Period, Qty, Rate, Unsupported,
};
use ledgerly_gst_formats::gstr1::{
    B2bInvoiceType, CdnurType, Gstr1, HsnRow, ItemTax, LineItem, NoteKind,
};
use ledgerly_model::{Books, EcommerceSection, TypeOver};
use time::Month;

use crate::GstError;
use crate::advance_book::advance_tables;
use crate::gstr1::{Bucket, EcoTables, build_gstr1_with_documents, ecommerce_tables, exempt_note};
use crate::gstr3b::{Gstr3bWorking, build_gstr3b_with_facts};
use crate::own_transfers::books_for_return;
use crate::pack::RulePack;
use crate::return_facts::ReturnFacts;
use crate::voucher_label::voucher_name;

/// The taxable value and tax of a table 4 row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gstr9Amounts {
    /// Taxable value.
    pub taxable: Paise,
    /// Central tax.
    pub central: Paise,
    /// State or Union territory tax.
    pub state_ut: Paise,
    /// Integrated tax.
    pub integrated: Paise,
    /// Compensation cess.
    pub cess: Paise,
}

impl Gstr9Amounts {
    fn add(&mut self, other: Gstr9Amounts) -> Result<(), GstError> {
        self.taxable = self.taxable.checked_add(other.taxable)?;
        self.central = self.central.checked_add(other.central)?;
        self.state_ut = self.state_ut.checked_add(other.state_ut)?;
        self.integrated = self.integrated.checked_add(other.integrated)?;
        self.cess = self.cess.checked_add(other.cess)?;
        Ok(())
    }

    fn negated(self) -> Result<Gstr9Amounts, GstError> {
        Ok(Gstr9Amounts {
            taxable: self.taxable.checked_neg()?,
            central: self.central.checked_neg()?,
            state_ut: self.state_ut.checked_neg()?,
            integrated: self.integrated.checked_neg()?,
            cess: self.cess.checked_neg()?,
        })
    }

    fn of_line(line: &LineItem) -> Gstr9Amounts {
        let (central, state_ut, integrated) = match line.tax {
            ItemTax::Igst(i) => (Paise::ZERO, Paise::ZERO, i),
            ItemTax::CgstSgst { cgst, sgst } => (cgst, sgst, Paise::ZERO),
        };
        Gstr9Amounts {
            taxable: line.taxable,
            central,
            state_ut,
            integrated,
            cess: line.cess,
        }
    }
}

/// A row of table 4: "Details of advances, inward and outward supplies made during the financial
/// year on which tax is payable".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Table4Row {
    /// 4A Supplies made to un-registered persons (B2C).
    A,
    /// 4B Supplies made to registered persons (B2B).
    B,
    /// 4C Zero rated supply (Export) on payment of tax (except supplies to SEZs).
    C,
    /// 4D Supply to SEZs on payment of tax.
    D,
    /// 4E Deemed Exports.
    E,
    /// 4F Advances on which tax has been paid but invoice has not been issued.
    F,
    /// 4G Inward supplies on which tax is to be paid on reverse charge basis.
    G,
    /// 4G1 Supplies on which e-commerce operator is required to pay tax as per section 9(5).
    G1,
    /// 4H Sub-total (A to G1 above).
    H,
    /// 4I Credit Notes issued in respect of transactions specified in (B) to (E) above (-).
    I,
    /// 4J Debit Notes issued in respect of transactions specified in (B) to (E) above (+).
    J,
    /// 4K Supplies / tax declared through Amendments (+).
    K,
    /// 4L Supplies / tax reduced through Amendments (-).
    L,
    /// 4M Sub-total (I to L above).
    M,
    /// 4N Supplies and advances on which tax is to be paid (H + M) above.
    N,
}

impl Table4Row {
    /// Every row, in the form's order.
    pub const ALL: [Table4Row; 15] = [
        Table4Row::A,
        Table4Row::B,
        Table4Row::C,
        Table4Row::D,
        Table4Row::E,
        Table4Row::F,
        Table4Row::G,
        Table4Row::G1,
        Table4Row::H,
        Table4Row::I,
        Table4Row::J,
        Table4Row::K,
        Table4Row::L,
        Table4Row::M,
        Table4Row::N,
    ];

    /// The row's number in the form, for example `4G1`.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Table4Row::A => "4A",
            Table4Row::B => "4B",
            Table4Row::C => "4C",
            Table4Row::D => "4D",
            Table4Row::E => "4E",
            Table4Row::F => "4F",
            Table4Row::G => "4G",
            Table4Row::G1 => "4G1",
            Table4Row::H => "4H",
            Table4Row::I => "4I",
            Table4Row::J => "4J",
            Table4Row::K => "4K",
            Table4Row::L => "4L",
            Table4Row::M => "4M",
            Table4Row::N => "4N",
        }
    }
}

/// A row of table 5: "Details of Outward supplies made during the financial year on which tax is
/// not payable".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Table5Row {
    /// 5A Zero rated supply (Export) without payment of tax.
    A,
    /// 5B Supply to SEZs without payment of tax.
    B,
    /// 5C Supplies on which tax is to be paid by the recipient on reverse charge basis.
    C,
    /// 5C1 Supplies on which tax is to be paid by e-commerce operators as per section 9(5).
    C1,
    /// 5D Exempted.
    D,
    /// 5E Nil Rated.
    E,
    /// 5F Non-GST supply (includes 'no supply').
    F,
    /// 5G Sub-total (A to F above).
    G,
    /// 5H Credit Notes issued in respect of transactions specified in A to F above (-).
    H,
    /// 5I Debit Notes issued in respect of transactions specified in A to F above (+).
    I,
    /// 5J Supplies declared through Amendments (+).
    J,
    /// 5K Supplies reduced through Amendments (-).
    K,
    /// 5L Sub-Total (H to K above).
    L,
    /// 5M Turnover on which tax is not to be paid (G + L above).
    M,
    /// 5N Total Turnover (including advances) (4N + 5M - 4G - 4G1 above).
    N,
}

impl Table5Row {
    /// Every row, in the form's order.
    pub const ALL: [Table5Row; 15] = [
        Table5Row::A,
        Table5Row::B,
        Table5Row::C,
        Table5Row::C1,
        Table5Row::D,
        Table5Row::E,
        Table5Row::F,
        Table5Row::G,
        Table5Row::H,
        Table5Row::I,
        Table5Row::J,
        Table5Row::K,
        Table5Row::L,
        Table5Row::M,
        Table5Row::N,
    ];

    /// The row's number in the form, for example `5C1`.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Table5Row::A => "5A",
            Table5Row::B => "5B",
            Table5Row::C => "5C",
            Table5Row::C1 => "5C1",
            Table5Row::D => "5D",
            Table5Row::E => "5E",
            Table5Row::F => "5F",
            Table5Row::G => "5G",
            Table5Row::H => "5H",
            Table5Row::I => "5I",
            Table5Row::J => "5J",
            Table5Row::K => "5K",
            Table5Row::L => "5L",
            Table5Row::M => "5M",
            Table5Row::N => "5N",
        }
    }
}

/// A table 17 row: the HSN-wise summary of outward supplies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table17Row {
    /// HSN or SAC code.
    pub hsn: Hsn,
    /// Unit quantity code (`NA` for services).
    pub uqc: String,
    /// Total quantity, net of returns.
    pub qty: Qty,
    /// Taxable value.
    pub taxable: Paise,
    /// Rate of tax in percent.
    pub rate: Rate,
    /// Central tax.
    pub central: Paise,
    /// State or Union territory tax.
    pub state_ut: Paise,
    /// Integrated tax.
    pub integrated: Paise,
    /// Compensation cess.
    pub cess: Paise,
}

/// The GSTR-9 working of one financial year.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gstr9Working {
    /// The registration.
    pub gstin: Gstin,
    /// The financial year.
    pub year: FinancialYear,
    /// Table 4, every row in the form's order.
    pub table4: Vec<(Table4Row, Outcome<Gstr9Amounts>)>,
    /// Table 5 (taxable values), every row in the form's order.
    pub table5: Vec<(Table5Row, Outcome<Paise>)>,
    /// Table 17.
    pub table17: Outcome<Vec<Table17Row>>,
}

impl Gstr9Working {
    /// The figure of a table 4 row.
    #[must_use]
    pub fn row4(&self, row: Table4Row) -> Option<&Outcome<Gstr9Amounts>> {
        self.table4.iter().find(|(r, _)| *r == row).map(|(_, v)| v)
    }

    /// The figure of a table 5 row.
    #[must_use]
    pub fn row5(&self, row: Table5Row) -> Option<&Outcome<Paise>> {
        self.table5.iter().find(|(r, _)| *r == row).map(|(_, v)| v)
    }
}

/// The sums of the twelve months.
#[derive(Default)]
struct Sums {
    t4: BTreeMap<Table4Row, Gstr9Amounts>,
    t5: BTreeMap<Table5Row, Paise>,
    hsn: BTreeMap<(String, String, Decimal), Table17Row>,
    hsn_short: bool,
    rc: Option<Unsupported>,
    /// Why 5C1 is not worked out: the first voucher that holds a month's Table 14(b) back.
    operator_pays: Option<Unsupported>,
}

impl Sums {
    fn add4(&mut self, row: Table4Row, amounts: Gstr9Amounts) -> Result<(), GstError> {
        self.t4.entry(row).or_default().add(amounts)
    }

    fn add5(&mut self, row: Table5Row, value: Paise) -> Result<(), GstError> {
        let cell = self.t5.entry(row).or_insert(Paise::ZERO);
        *cell = cell.checked_add(value)?;
        Ok(())
    }
}

/// Builds GSTR-9 tables 4, 5 and 17 of `year` for `gstin` from the books (see the module docs).
/// `today` decides whether the year has ended. Nothing is recorded about the company's returns:
/// 4G1 is `Unsupported` (see [`build_gstr9_with_facts`]).
///
/// # Errors
/// As [`build_gstr1_with_documents`] and [`build_gstr3b_with_facts`], and [`GstError::Money`] on overflow.
pub fn build_gstr9(
    books: &Books,
    gstin: &Gstin,
    year: FinancialYear,
    today: Date,
    pack: &RulePack,
) -> Result<Outcome<Gstr9Working>, GstError> {
    build_gstr9_with_facts(books, gstin, year, today, pack, &ReturnFacts::default())
}

/// As [`build_gstr9`], with what the company records about its returns.
///
/// # Errors
/// As [`build_gstr9`].
pub fn build_gstr9_with_facts(
    books: &Books,
    gstin: &Gstin,
    year: FinancialYear,
    today: Date,
    pack: &RulePack,
    facts: &ReturnFacts,
) -> Result<Outcome<Gstr9Working>, GstError> {
    let end = year.end()?;
    if year.start.month() != Month::April || year.start.day() != 1 {
        return Ok(Outcome::unsupported(
            "GSTR-9 for a year that does not start on 1 April",
            "the annual return is for the financial year, 1 April to 31 March",
        ));
    }
    if today <= end {
        return Ok(Outcome::unsupported(
            format!("GSTR-9 for {}", year.label()),
            format!("the financial year ends on {end}; its annual return is worked out after that"),
        ));
    }
    if books.company.books_begin > year.start {
        return Ok(Outcome::unsupported(
            format!("GSTR-9 for {}", year.label()),
            format!(
                "the books begin on {}, after the year's start, so they do not hold the whole year",
                books.company.books_begin
            ),
        ));
    }
    let view = match books_for_return(books, gstin, Period::new(year.start, end)?, "GSTR-9")? {
        Outcome::Value(view) => view,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let books = view.as_ref();
    let mut sums = Sums::default();
    let mut from = year.start;
    while from <= end {
        let period = month_of(from)?;
        if left_to_gstr4(books, gstin, year, period)? {
            from = next_month(from)?;
            continue;
        }
        let gstr1 = match build_gstr1_with_documents(books, gstin, period, pack, &[])? {
            Outcome::Value((gstr1, buckets)) => {
                if let Some(stop) = buckets.iter().find(|b| {
                    matches!(b.bucket, Bucket::Mismatch | Bucket::NeedsCorrection) && !b.in_tables
                }) {
                    return Ok(Outcome::unsupported(
                        format!("GSTR-9 for {}", year.label()),
                        format!(
                            "GSTR-1 of {} {} is not complete: {}: {}",
                            from.month(),
                            from.year(),
                            voucher_name(books, stop.voucher),
                            stop.reason.as_deref().unwrap_or("it is not placed")
                        ),
                    ));
                }
                if buckets.iter().any(|b| b.bucket == Bucket::NeedsCorrection) {
                    sums.hsn_short = true;
                }
                gstr1
            }
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Some(u) = not_in_the_rows(books, gstin, period, pack, year)? {
            return Ok(Outcome::Unsupported(u));
        }
        add_gstr1(&gstr1, &mut sums)?;
        match ecommerce_tables(books, gstin, period, pack)? {
            Outcome::Value(eco) => add_operator_pays(&eco, &mut sums)?,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
        if sums.rc.is_none() {
            let w = build_gstr3b_with_facts(books, gstin, period, pack, None, facts)?;
            add_reverse_charge(w, &mut sums)?;
        }
        from = next_month(from)?;
    }
    Ok(Outcome::Value(assemble(gstin, year, sums, facts)?))
}

/// Why a month holds something the rows here cannot take, which refuses the year: advances
/// received, or a credit note on exempt, nil-rated or non-GST supplies. For the note, FORM
/// GSTR-9 instruction, row 5H: the credit notes on 5D, 5E and 5F go in a row of their own (CGST
/// Rules Part B, <https://cbic-gst.gov.in/pdf/CGST-Rules-2017-Part-B-Forms.pdf>, read 2026-12-25),
/// while Table 8 of GSTR-1 is net of them (`gstr1::nil_notes`).
fn not_in_the_rows(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    pack: &RulePack,
    year: FinancialYear,
) -> Result<Option<Unsupported>, GstError> {
    if !advance_tables(books, gstin, period, pack)?.is_empty() {
        let from = period.from();
        return Ok(Some(Unsupported {
            what: format!("GSTR-9 for {}", year.label()),
            reason: format!(
                "{} {} has advances received (GSTR-1 Tables 11A and 11B), and the advances of a year are not worked out here",
                from.month(),
                from.year()
            ),
        }));
    }
    Ok(exempt_note(books, gstin, period, pack)?.map(|note| Unsupported {
        what: format!("GSTR-9 for {}", year.label()),
        reason: format!(
            "{} is a credit note on exempt, nil-rated or non-GST supplies: row 5H asks for it apart from rows 5D to 5F, and GSTR-1 Table 8 holds only the net; work these rows out by hand",
            voucher_name(books, note)
        ),
    }))
}

/// Whether `period` is a composition month of a year that is not wholly composition: a taxpayer who
/// opted out in the year files GSTR-9 for the period taxed at normal rates (GST portal FAQ, see
/// [`crate::registration_type`]). A year wholly under composition is refused by its first month.
fn left_to_gstr4(
    books: &Books,
    gstin: &Gstin,
    year: FinancialYear,
    period: Period,
) -> Result<bool, GstError> {
    let whole = Period::new(year.start, year.end()?)?;
    let registrations = &books.company.registrations;
    Ok(registrations.iter().any(|r| {
        r.gstin == *gstin
            && r.type_over(period) == TypeOver::Composition
            && r.type_over(whole) != TypeOver::Composition
    }))
}

fn month_of(first: Date) -> Result<Period, GstError> {
    let last = next_month(first)?
        .previous_day()
        .ok_or_else(|| invalid("a month has no last day"))?;
    Ok(Period::new(first, last)?)
}

fn next_month(first: Date) -> Result<Date, GstError> {
    let month = first.month().next();
    let year = if month == Month::January {
        first.year() + 1
    } else {
        first.year()
    };
    Date::from_calendar_date(year, month, 1).map_err(|e| invalid(&e.to_string()))
}

fn invalid(reason: &str) -> GstError {
    GstError::Invalid {
        field: "financial year".to_owned(),
        reason: reason.to_owned(),
    }
}

/// A month's GSTR-3B 3.1(d) into 4G, or why the row is not worked out.
fn add_reverse_charge(working: Outcome<Gstr3bWorking>, sums: &mut Sums) -> Result<(), GstError> {
    let row = match working {
        Outcome::Value(w) => w.inward_reverse_charge,
        Outcome::Unsupported(u) => Outcome::Unsupported(u),
    };
    match row {
        Outcome::Value(rc) => sums.add4(
            Table4Row::G,
            Gstr9Amounts {
                taxable: rc.taxable_value,
                central: rc.tax.central,
                state_ut: rc.tax.state_ut,
                integrated: rc.tax.integrated,
                cess: rc.tax.cess,
            },
        ),
        Outcome::Unsupported(u) => {
            sums.rc = Some(u);
            Ok(())
        }
    }
}

/// A month's Table 14(b) into 5C1. A voucher that holds the row back makes 5C1 `Unsupported`; one
/// that holds only Table 14(a) back does not, as those sales are in their own tables.
fn add_operator_pays(eco: &EcoTables, sums: &mut Sums) -> Result<(), GstError> {
    for row in &eco.pays_95 {
        sums.add5(Table5Row::C1, row.net_value)?;
    }
    if sums.operator_pays.is_none()
        && let Some(issue) = eco
            .issues
            .iter()
            .find(|i| i.section == EcommerceSection::Pays95)
    {
        sums.operator_pays = Some(not_recorded("5C1", &issue.reason));
    }
    Ok(())
}

fn add_gstr1(g: &Gstr1, sums: &mut Sums) -> Result<(), GstError> {
    for party in &g.b2b {
        for inv in &party.invoices {
            for item in &inv.items {
                let a = Gstr9Amounts::of_line(item);
                if inv.reverse_charge {
                    sums.add5(Table5Row::C, a.taxable)?;
                } else {
                    match inv.inv_type {
                        B2bInvoiceType::Regular => sums.add4(Table4Row::B, a)?,
                        B2bInvoiceType::SezWithPayment => sums.add4(Table4Row::D, a)?,
                        B2bInvoiceType::DeemedExport => sums.add4(Table4Row::E, a)?,
                        B2bInvoiceType::SezWithoutPayment => sums.add5(Table5Row::B, a.taxable)?,
                    }
                }
            }
        }
    }
    for group in &g.b2cl {
        for inv in &group.invoices {
            for item in &inv.items {
                sums.add4(Table4Row::A, Gstr9Amounts::of_line(item))?;
            }
        }
    }
    for row in &g.b2cs {
        sums.add4(Table4Row::A, Gstr9Amounts::of_line(&row.line))?;
    }
    for group in &g.exp {
        for inv in &group.invoices {
            for item in &inv.items {
                if group.with_payment {
                    sums.add4(
                        Table4Row::C,
                        Gstr9Amounts {
                            taxable: item.taxable,
                            integrated: item.igst,
                            cess: item.cess,
                            ..Gstr9Amounts::default()
                        },
                    )?;
                } else {
                    sums.add5(Table5Row::A, item.taxable)?;
                }
            }
        }
    }
    for party in &g.cdnr {
        for note in &party.notes {
            let on_table5 =
                note.reverse_charge || note.inv_type == B2bInvoiceType::SezWithoutPayment;
            for item in &note.items {
                add_note(sums, note.kind, on_table5, Gstr9Amounts::of_line(item))?;
            }
        }
    }
    for note in &g.cdnur {
        for item in &note.items {
            let a = Gstr9Amounts::of_line(item);
            match note.ur_type {
                CdnurType::B2cl { .. } => match note.kind {
                    NoteKind::Credit => sums.add4(Table4Row::A, a.negated()?)?,
                    NoteKind::Debit => sums.add4(Table4Row::A, a)?,
                },
                CdnurType::ExportWithPayment => add_note(sums, note.kind, false, a)?,
                CdnurType::ExportWithoutPayment => add_note(sums, note.kind, true, a)?,
            }
        }
    }
    for nil in &g.nil {
        sums.add5(Table5Row::D, nil.exempt)?;
        sums.add5(Table5Row::E, nil.nil_rated)?;
        sums.add5(Table5Row::F, nil.non_gst)?;
    }
    for h in &g.hsn {
        add_hsn(sums, h)?;
    }
    Ok(())
}

/// A note adds to 4I or 4J (on 4B to 4E), or to 5H or 5I (on 5A to 5F). Both are shown as
/// positive figures; the form's (-) and (+) say how they count.
fn add_note(
    sums: &mut Sums,
    kind: NoteKind,
    on_table5: bool,
    a: Gstr9Amounts,
) -> Result<(), GstError> {
    match (kind, on_table5) {
        (NoteKind::Credit, false) => sums.add4(Table4Row::I, a),
        (NoteKind::Debit, false) => sums.add4(Table4Row::J, a),
        (NoteKind::Credit, true) => sums.add5(Table5Row::H, a.taxable),
        (NoteKind::Debit, true) => sums.add5(Table5Row::I, a.taxable),
    }
}

fn add_hsn(sums: &mut Sums, h: &HsnRow) -> Result<(), GstError> {
    let key = (h.hsn.as_str().to_owned(), h.uqc.clone(), h.rate.0);
    let row = sums.hsn.entry(key).or_insert_with(|| Table17Row {
        hsn: h.hsn.clone(),
        uqc: h.uqc.clone(),
        qty: Qty::ZERO,
        taxable: Paise::ZERO,
        rate: h.rate,
        central: Paise::ZERO,
        state_ut: Paise::ZERO,
        integrated: Paise::ZERO,
        cess: Paise::ZERO,
    });
    row.qty = Qty(row
        .qty
        .0
        .checked_add(h.qty.0)
        .ok_or_else(|| invalid("a table 17 quantity is too large"))?);
    row.taxable = row.taxable.checked_add(h.taxable)?;
    row.central = row.central.checked_add(h.cgst)?;
    row.state_ut = row.state_ut.checked_add(h.sgst)?;
    row.integrated = row.integrated.checked_add(h.igst)?;
    row.cess = row.cess.checked_add(h.cess)?;
    Ok(())
}

fn not_recorded(row: &str, reason: &str) -> Unsupported {
    Unsupported {
        what: format!("GSTR-9 row {row}"),
        reason: reason.to_owned(),
    }
}

const OPERATOR_NOT_SAID: &str = "whether this company is an e-commerce operator that pays tax under section 9(5) is not recorded; record it (`ledgerly gst-facts operator`)";
const OPERATOR_SIDE: &str = "this company pays tax as an e-commerce operator under section 9(5), and the supplies made through it (GSTR-1 Table 15) are not worked out from the books";
const NO_FILING: &str = "amendments correct returns already filed, and the books keep no record of what was filed; the books' figures already hold any amendment";

fn assemble(
    gstin: &Gstin,
    year: FinancialYear,
    sums: Sums,
    facts: &ReturnFacts,
) -> Result<Gstr9Working, GstError> {
    let table4 = table4(&sums, facts)?;
    let table5 = table5(&sums)?;
    let table17 = if sums.hsn_short {
        Outcome::unsupported(
            "GSTR-9 table 17",
            "a voucher of the year is short of an HSN or unit quantity code, so its GSTR-1 table 12 row is missing",
        )
    } else {
        Outcome::Value(sums.hsn.into_values().collect())
    };
    Ok(Gstr9Working {
        gstin: gstin.clone(),
        year,
        table4,
        table5,
        table17,
    })
}

fn table4(
    sums: &Sums,
    facts: &ReturnFacts,
) -> Result<Vec<(Table4Row, Outcome<Gstr9Amounts>)>, GstError> {
    let g1 = match facts.pays_as_operator {
        Some(false) => Ok(Gstr9Amounts::default()),
        Some(true) => Err(not_recorded("4G1", OPERATOR_SIDE)),
        None => Err(not_recorded("4G1", OPERATOR_NOT_SAID)),
    };
    let t4 = |row: Table4Row| sums.t4.get(&row).copied().unwrap_or_default();
    let mut table4 = Vec::new();
    for row in Table4Row::ALL {
        let value = match row {
            Table4Row::A
            | Table4Row::B
            | Table4Row::C
            | Table4Row::D
            | Table4Row::E
            | Table4Row::F
            | Table4Row::I
            | Table4Row::J => Outcome::Value(t4(row)),
            Table4Row::G => match &sums.rc {
                None => Outcome::Value(t4(row)),
                Some(u) => Outcome::Unsupported(u.clone()),
            },
            Table4Row::G1 => match &g1 {
                Ok(a) => Outcome::Value(*a),
                Err(u) => Outcome::Unsupported(u.clone()),
            },
            Table4Row::H => match (&sums.rc, &g1) {
                (Some(_), _) => Outcome::Unsupported(not_recorded(
                    "4H",
                    "it adds up 4G, which is not worked out",
                )),
                (None, Err(_)) => Outcome::Unsupported(not_recorded(
                    "4H",
                    "it adds up 4G1, which is not worked out",
                )),
                (None, Ok(g1)) => {
                    let mut total = *g1;
                    for r in [
                        Table4Row::A,
                        Table4Row::B,
                        Table4Row::C,
                        Table4Row::D,
                        Table4Row::E,
                        Table4Row::F,
                        Table4Row::G,
                    ] {
                        total.add(t4(r))?;
                    }
                    Outcome::Value(total)
                }
            },
            Table4Row::K | Table4Row::L => {
                Outcome::Unsupported(not_recorded(row.code(), NO_FILING))
            }
            Table4Row::M | Table4Row::N => Outcome::Unsupported(not_recorded(
                row.code(),
                "it adds up 4K and 4L, which are not worked out",
            )),
        };
        table4.push((row, value));
    }
    Ok(table4)
}

fn table5(sums: &Sums) -> Result<Vec<(Table5Row, Outcome<Paise>)>, GstError> {
    let t5 = |row: Table5Row| sums.t5.get(&row).copied().unwrap_or(Paise::ZERO);
    let c1 = match &sums.operator_pays {
        Some(u) => Outcome::Unsupported(u.clone()),
        None => Outcome::Value(t5(Table5Row::C1)),
    };
    let mut table5 = Vec::new();
    for row in Table5Row::ALL {
        let value = match row {
            Table5Row::A
            | Table5Row::B
            | Table5Row::C
            | Table5Row::D
            | Table5Row::E
            | Table5Row::F
            | Table5Row::H
            | Table5Row::I => Outcome::Value(t5(row)),
            Table5Row::C1 => c1.clone(),
            Table5Row::G => match &c1 {
                Outcome::Value(c1) => {
                    let mut total = *c1;
                    for r in [
                        Table5Row::A,
                        Table5Row::B,
                        Table5Row::C,
                        Table5Row::D,
                        Table5Row::E,
                        Table5Row::F,
                    ] {
                        total = total.checked_add(t5(r))?;
                    }
                    Outcome::Value(total)
                }
                Outcome::Unsupported(_) => Outcome::Unsupported(not_recorded(
                    "5G",
                    "it adds up 5C1, which is not worked out",
                )),
            },
            Table5Row::J | Table5Row::K => {
                Outcome::Unsupported(not_recorded(row.code(), NO_FILING))
            }
            Table5Row::L | Table5Row::M | Table5Row::N => Outcome::Unsupported(not_recorded(
                row.code(),
                "it adds up 5J and 5K, which are not worked out",
            )),
        };
        table5.push((row, value));
    }
    Ok(table5)
}
