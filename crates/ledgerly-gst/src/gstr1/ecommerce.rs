//! GSTR-1 Table 14, the supplies made through e-commerce operators (round s99).
//!
//! Sources, read 2026-12-20: notification 26/2022-Central Tax, the form's Table 14 with its table
//! specific instructions
//! (<https://gstcouncil.gov.in/sites/default/files/2024-05/ct26-2022.pdf>), and the GSTN advisory
//! on the new Tables 14 and 15
//! (<https://tutorial.gst.gov.in/downloads/news/updated_advisory_new_table1415_cr23892_sj_10.01.2024.pdf>).
//!
//! * Row (a), operator liable to collect tax at source under section 52: "Details of the supplies
//!   reported in any table from 4 to 10, made through e-commerce operator ... shall be reported by
//!   the supplier". The sale stays in its own table (4, 5, 7 and the notes of 9B) and the row
//!   summarises it by operator GSTIN. The form's Table 4A and 5A say "including supplies made
//!   through e-commerce operator" and Table 7 is one consolidated table, so nothing is split out
//!   of them. Table 8 is one of "tables 4 to 10", so a nil-rated, exempt or non-GST line of the sale
//!   is in the row's net value, with no tax. So is such a line of a credit note, taken off: whether
//!   it is in Table 8 or in 9B is not settled (the `nil_notes` module), but both are of 4 to 10.
//! * Row (b), operator liable to pay tax under section 9(5): "Tax on such supplies shall be paid
//!   by the ECO and not by the supplier"; the advisory says the row is "net of credit / debit
//!   note" and flows to GSTR-3B 3.1.1(ii). The instructions of Tables 4A, 4B and 8 say supplies
//!   under section 9(5) are not reported there; the GSTR-3B advisory on Table 3.1.1
//!   (<https://tutorial.gst.gov.in/downloads/news/gstr_3b_sec_9_5_advisory_19_07_22.pdf>) says the
//!   supplier "shall not include such supplies in Table 3.1(a)" and that the table is not for
//!   supplies of goods. The instructions of Tables 5 and 7 are silent; the sale is taken out of
//!   them too, because 3.1(a) is filled from them and the advisory keeps the sale out of 3.1(a).
//!   Table 12 follows the same tables (the GSTN advisory on Table 12 names the sources of its two
//!   tabs, and Table 14 is not one), so a section 9(5) sale is in no HSN row. Table 13 still counts
//!   the invoice, which was issued.
//!
//! A credit note takes the operator and section of the invoice it corrects, found through its
//! reference, and reduces that operator's row. A row that a period's notes take below zero is given as it is from
//! September 2024 (round s111): GSTR-3B 3.1.1(ii), filled from Table 14(b), takes negative values
//! "from September,2024 onwards" (manual "Create and Submit GSTR-3B", step 8.2(b),
//! <https://tutorial.gst.gov.in/userguide/returns/Create_and_Submit_GSTR3B.htm>), and the amounts
//! of Table 14, as amended in 14A, "can be positive or negative as it is reported at summary level"
//! (manual "Creation of Outward Supplies Return in GSTR-1", note 21.5.1,
//! <https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm>;
//! both read 2026-12-25). No page read says so for an earlier period: there such a row is not
//! written and each note in it is named. A sale that is a deemed export, a supply to an SEZ, an export or
//! to a UIN holder, a section 9(5) sale with an exempt, nil-rated or non-GST line or with a line
//! of goods, a sale naming a ledger that is not marked as an operator, and a credit note whose
//! invoice cannot be found while the books hold sales through an operator, are left out with
//! their reason (`NeedsCorrection`). The GSTR-1 file has no Table 14 here: its keys are not given
//! by a source read, so the file is refused for a period that has it.

use std::collections::BTreeMap;

use ledgerly_core::{Gstin, Outcome, Paise, Period, VoucherId};
use ledgerly_gst_formats::gstr1::B2bInvoiceType;
use ledgerly_model::{
    BaseVoucherKind, Books, EcommerceSection, EcommerceSupply, Voucher, VoucherStatus,
};

use super::{
    Ctx, Eval, Group, LineClass, Recipient, Shape, Step, Stop, Sums, evaluate_period, hsn_facts,
    needs, original_invoice,
};
use crate::GstError;
use crate::gstr3b::NEGATIVE_3_1_FROM;
use crate::pack::RulePack;
use crate::registration::registration_books;

/// One row of Table 14: the net supplies through one operator, with the tax on them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EcoRow {
    /// The operator's GSTIN.
    pub operator: Gstin,
    /// Net value of supplies: the taxable value of the sales less that of the credit notes.
    pub net_value: Paise,
    /// Integrated tax.
    pub integrated: Paise,
    /// Central tax.
    pub central: Paise,
    /// State or union territory tax.
    pub state_ut: Paise,
    /// Cess.
    pub cess: Paise,
}

/// A voucher that keeps a row of Table 14 from being written, with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EcoIssue {
    /// The voucher.
    pub voucher: VoucherId,
    /// The row it holds back: section 52 (Table 14(a)) or section 9(5) (Table 14(b)).
    pub section: EcommerceSection,
    /// What is wrong and what to do.
    pub reason: String,
}

/// Table 14 of one period.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EcoTables {
    /// Row (a): operators liable to collect tax at source under section 52, by GSTIN.
    pub collects_52: Vec<EcoRow>,
    /// Row (b): operators liable to pay the tax under section 9(5), by GSTIN.
    pub pays_95: Vec<EcoRow>,
    /// Vouchers that hold a row back: debit notes, and before September 2024 the credit notes that
    /// take a row below zero (that row is not in the lists above).
    pub issues: Vec<EcoIssue>,
}

impl EcoTables {
    /// `true` when the period has nothing in Table 14.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.collects_52.is_empty() && self.pays_95.is_empty() && self.issues.is_empty()
    }
}

/// Table 14 for `gstin` and `period`, from the same vouchers and rows as GSTR-1
/// ([`super::build_gstr1_with_documents`]); `Unsupported` wherever that is.
///
/// # Errors
/// As [`super::build_gstr1`].
pub fn ecommerce_tables(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    pack: &RulePack,
) -> Result<Outcome<EcoTables>, GstError> {
    let view = match registration_books(books, gstin)? {
        Outcome::Value(view) => view,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let books = view.as_ref();
    let evals = match evaluate_period(books, gstin, period, pack)? {
        Outcome::Value(e) => e,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let mut tables = tables_from_evals(books, &evals, period)?;
    debit_note_issues(books, period, &mut tables);
    Ok(Outcome::Value(tables))
}

/// A debit note dated in the period whose reference names a sale through an operator. The
/// advisory says Table 14 is "net of credit / debit note", but a debit note is either a purchase
/// return or, raised on a customer (round s105), held back from such a sale, so the row would be
/// short: the note is named and the table is not complete.
fn debit_note_issues(books: &Books, period: Period, out: &mut EcoTables) {
    for v in books.vouchers.values() {
        let is_debit_note = books
            .masters
            .voucher_types
            .get(&v.type_id)
            .is_some_and(|t| t.base == BaseVoucherKind::DebitNote);
        let live = match v.status {
            VoucherStatus::Regular | VoucherStatus::PostDated => true,
            VoucherStatus::Optional | VoucherStatus::Cancelled => false,
        };
        if !is_debit_note || !live || !period.contains(v.date) {
            continue;
        }
        if let Some(supply) = original_invoice(books, v)
            .ok()
            .and_then(|o| o.rare.ecommerce)
        {
            let name = v
                .number
                .as_deref()
                .map_or_else(|| "a debit note".to_owned(), |n| format!("debit note {n}"));
            out.issues.push(EcoIssue {
                voucher: v.id,
                section: supply.section,
                reason: format!(
                    "{name}: a debit note on a sale through an e-commerce operator is not worked out, so Table 14 would not be net of it; adjust the row in the portal by hand",
                ),
            });
        }
    }
}

/// What a voucher adds to Table 14.
pub(super) struct EcoShare {
    /// Section 52 or section 9(5).
    pub(super) section: EcommerceSection,
    /// The operator's GSTIN.
    pub(super) operator: Gstin,
    /// A credit note: its amounts come off the row.
    pub(super) credit: bool,
    /// The taxable value and rounded tax of the voucher's rate rows, added.
    pub(super) amount: Sums,
}

/// The operator and section of a sale, or of the invoice a credit note corrects. `Ok(None)` for
/// a sale not made through an operator; an `Err` is the reason a credit note cannot be told: its
/// invoice is not found while the books hold sales through an operator.
pub(crate) fn supply_of(
    books: &Books,
    v: &Voucher,
    is_note: bool,
) -> Result<Option<EcommerceSupply>, String> {
    if !is_note {
        return Ok(v.rare.ecommerce);
    }
    match original_invoice(books, v) {
        Ok(original) => Ok(original.rare.ecommerce),
        Err(stop) if books_use_ecommerce(books) => Err(format!(
            "{}; the books record sales through an e-commerce operator, and a credit note takes the operator of its invoice",
            stop.reason
        )),
        Err(_) => Ok(None),
    }
}

/// Whether any voucher of the books names an e-commerce operator.
fn books_use_ecommerce(books: &Books) -> bool {
    books.vouchers.values().any(|v| v.rare.ecommerce.is_some())
}

/// The GSTIN of the operator a sale names, or why it cannot be read.
pub(crate) fn operator_gstin(books: &Books, supply: &EcommerceSupply) -> Result<Gstin, String> {
    let Some(ledger) = books.masters.ledgers.get(&supply.operator) else {
        return Err(
            "the sale names an e-commerce operator ledger that is not in the books; choose the operator again"
                .to_owned(),
        );
    };
    ledger
        .party
        .as_ref()
        .and_then(|p| p.ecommerce_operator.clone())
        .ok_or_else(|| {
            format!(
                "ledger `{}` is named as the e-commerce operator but is not marked as one; open it and fill in E-commerce operator GSTIN",
                ledger.name
            )
        })
}

/// What the voucher adds to Table 14, or why it cannot be placed. `None` for a sale not made
/// through an operator.
pub(super) fn judge(
    c: &Ctx<'_>,
    is_note: bool,
    classes: &[LineClass],
    shape: Shape,
    recipient: &Recipient,
    groups: &[Group],
) -> Step<Option<EcoShare>> {
    let supply = match supply_of(c.books, c.v, is_note) {
        Ok(Some(s)) => s,
        Ok(None) => return Ok(Ok(None)),
        Err(reason) => return Ok(Err(needs(reason))),
    };
    let operator = match operator_gstin(c.books, &supply) {
        Ok(g) => g,
        Err(reason) => return Ok(Err(needs(reason))),
    };
    if let Err(stop) = ordinary_sale(shape, recipient) {
        return Ok(Err(stop));
    }
    if supply.section == EcommerceSection::Pays95
        && let Err(stop) = taxable_services(c, classes)?
    {
        return Ok(Err(stop));
    }
    let mut amount = Sums::default();
    for g in groups {
        amount = amount.plus(g.amt)?;
    }
    // Table 14(a) holds the supplies "reported in any table from 4 to 10" (notification
    // 26/2022-CT, read 2026-12-20), so a nil-rated, exempt or non-GST line (Table 8) is in its
    // net value, with no tax. Section 9(5) sales have no such line (see `taxable_services`).
    for (line, class) in c.breakup.lines.iter().zip(classes) {
        if matches!(class, LineClass::Nil(_)) {
            amount.taxable = amount.taxable.checked_add(line.taxable)?;
        }
    }
    Ok(Ok(Some(EcoShare {
        section: supply.section,
        operator,
        credit: is_note,
        amount,
    })))
}

/// Table 14 takes ordinary taxable sales to a registered or unregistered recipient in India.
fn ordinary_sale(shape: Shape, recipient: &Recipient) -> Result<(), Stop> {
    match shape {
        Shape::Domestic(B2bInvoiceType::Regular) => {}
        Shape::Domestic(
            B2bInvoiceType::DeemedExport
            | B2bInvoiceType::SezWithPayment
            | B2bInvoiceType::SezWithoutPayment,
        )
        | Shape::Export(_) => {
            return Err(needs(
                "unsupported: a sale through an e-commerce operator that is a deemed export, a supply to an SEZ or an export: no source read says how Table 14 takes it",
            ));
        }
    }
    match recipient {
        Recipient::Registered(_) | Recipient::Unregistered => Ok(()),
        Recipient::UinHolder(_) | Recipient::Overseas => Err(needs(
            "unsupported: a sale through an e-commerce operator to a UIN holder or a party outside India: no source read says how Table 14 takes it",
        )),
    }
}

/// A sale on which the operator pays the tax under section 9(5) has taxable lines of services
/// only: the GSTR-3B advisory says the table is not for goods, and Table 8 leaves such supplies
/// out, so another kind of line has no place.
fn taxable_services(c: &Ctx<'_>, classes: &[LineClass]) -> Step<()> {
    if classes.iter().any(|k| *k != LineClass::Taxable) {
        return Ok(Err(needs(
            "unsupported: a sale on which the e-commerce operator pays the tax under section 9(5) with an exempt, nil-rated or non-GST line: Table 8 leaves such supplies out and no source says where its other lines go",
        )));
    }
    for line in &c.breakup.lines {
        match hsn_facts(c, line)? {
            Ok((hsn, _, _)) if hsn.is_sac() => {}
            Ok((hsn, _, _)) => {
                return Ok(Err(needs(format!(
                    "unsupported: a sale on which the e-commerce operator pays the tax under section 9(5) has a line of goods (HSN {}): that section covers services only, so choose section 52 or correct the item",
                    hsn.as_str()
                ))));
            }
            Err(gap) => {
                return Ok(Err(needs(format!(
                    "a sale on which the e-commerce operator pays the tax under section 9(5) needs a service code (SAC) on every line to show it is a service: {}",
                    gap.reason
                ))));
            }
        }
    }
    Ok(Ok(()))
}

/// The two lists of Table 14 from the placed vouchers.
fn tables_from_evals(books: &Books, evals: &[Eval], period: Period) -> Result<EcoTables, GstError> {
    let mut rows: BTreeMap<(EcommerceSection, Gstin), Sums> = BTreeMap::new();
    let mut notes: BTreeMap<(EcommerceSection, Gstin), Vec<VoucherId>> = BTreeMap::new();
    for e in evals {
        let Some(share) = e.part.as_ref().and_then(|p| p.eco.as_ref()) else {
            continue;
        };
        let key = (share.section, share.operator.clone());
        let slot = rows.entry(key.clone()).or_default();
        *slot = slot.signed(share.amount, share.credit)?;
        if share.credit {
            notes.entry(key).or_default().push(e.id);
        }
    }
    let mut out = EcoTables::default();
    for ((section, operator), sums) in rows {
        if sums.below_zero() && period.from() < NEGATIVE_3_1_FROM {
            let ids = notes
                .get(&(section, operator.clone()))
                .cloned()
                .unwrap_or_default();
            for id in ids {
                out.issues.push(EcoIssue {
                    voucher: id,
                    section,
                    reason: format!(
                        "{}: the credit notes of this period take the Table 14({}) row of operator {operator} below zero, and no source read says the portal took that before September 2024; enter it on the portal by hand",
                        voucher_name(books, id),
                        if section == EcommerceSection::Collects52 { "a" } else { "b" },
                    ),
                });
            }
            continue;
        }
        if is_zero(sums) {
            continue;
        }
        let row = EcoRow {
            operator,
            net_value: sums.taxable,
            integrated: sums.igst,
            central: sums.cgst,
            state_ut: sums.sgst,
            cess: sums.cess,
        };
        match section {
            EcommerceSection::Collects52 => out.collects_52.push(row),
            EcommerceSection::Pays95 => out.pays_95.push(row),
        }
    }
    Ok(out)
}

fn is_zero(s: Sums) -> bool {
    [s.taxable, s.cgst, s.sgst, s.igst, s.cess]
        .iter()
        .all(|p| p.is_zero())
}

/// A voucher by its number, never its internal id.
fn voucher_name(books: &Books, id: VoucherId) -> String {
    books
        .vouchers
        .get(&id)
        .and_then(|v| v.number.as_deref())
        .map_or_else(
            || "a credit note".to_owned(),
            |n| format!("credit note {n}"),
        )
}
