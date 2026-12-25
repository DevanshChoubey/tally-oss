//! Export of a company's masters and vouchers in the other program's XML import form (S23, gap
//! report blocker 6: "Tally XML export ... removes the lock-in fear").
//!
//! The form is the one the help page on importing reads
//! (<https://help.tallysolutions.com/import-data-from-xml-or-json/>, read 2026-11-27): masters
//! and transactions are imported separately, so there are two documents, "All Masters" and
//! "Vouchers", written by [`ledgerly_tally_xml::writer`]. Whether the other program itself
//! accepts them is `pending` (no capture backs the shape, as the writer's own docs say); what is
//! tested is that this program's S22 file import ([`crate::file_import`]) reads them back into the
//! same books.
//!
//! # Written explicitly
//!
//! The S22 import fills some fields from defaults when a file leaves them out (an absent
//! `ISBILLWISEON` under Sundry Debtors is Yes, an absent `OPENINGBALANCE` is zero, an absent
//! status flag is not set). So every ledger is written with `OPENINGBALANCE` (negative for a
//! debit, the convention the import reads), `ISBILLWISEON` and `ISCOSTCENTRESON`, and every
//! voucher with `ISINVOICE`, `ISCANCELLED`, `ISOPTIONAL` and `ISPOSTDATED`, so nothing depends on
//! a default.
//!
//! # Identity
//!
//! An object that came from the other program keeps its `GUID`. Any other master gets the GUID
//! `ledgerly-<kind>-<id>` (the writer requires one), so a second import of the same file finds
//! the same objects. A voucher entered here gets the identity the caller gives for it
//! ([`export_books_as`]), which must tell this company's vouchers from another's; one with no
//! identity is written without a `GUID` (round s110).
//!
//! # Left out, and said
//!
//! Each of these is listed in [`XmlExport::left_out`] with the object and the reason; nothing is
//! dropped silently:
//! - cost categories and cost centres, and vouchers with inventory lines other than stock journals:
//!   these are not written yet (pending). Units, stock groups, godowns and stock items are (round s80,
//!   see `file_export_stock`), and stock journals (round s111, see `file_export_journal`). A batch
//!   goes with the opening stock or the stock journal it is in; one in neither is listed;
//! - party and bank details of a ledger (and the tax details of an other duty ledger; a GST duty
//!   ledger is written with its head and rate, a TDS or TCS one with its type of duty; a TDS or
//!   TCS role is not written, since the import does not read it), the cost-centre and bank allocations
//!   of a voucher line, a bill's due date or credit days, and a voucher's GST block and its
//!   supply and payment dates: the import's form carries no field for them yet. The tax amounts
//!   themselves are on the ledger lines and are exported;
//! - GST details (round s80, see `file_export_gst`): a ledger's classification and an
//!   item's dated rates are written when taxable at a rate, with HSN or SAC, nature of
//!   transaction and reverse-charge mark. A classification or rate history that is not taxable at
//!   a rate, an item's reverse-charge mark with no dated rate, and the CGST and SGST halves of a
//!   rate are listed or noted, not written;
//! - a ledger's opening bills, credit limit, default credit period and closing stock values, a
//!   voucher type's numbering, settings and classes, a group's aliases, the nature of a primary
//!   group made here, a voucher's price level, additional costs, series, input credit marks and
//!   workings, and the tags an earlier import kept on it (round s110);
//! - currency masters, the currency a ledger is kept in, and a voucher's amounts in a foreign
//!   currency (round s26): the S22 import does not read them back yet; the base amounts are
//!   exported.

use std::collections::{BTreeMap, BTreeSet};

use crate::file_export_journal::WrittenBatches;
use ledgerly_core::{DrCr, Paise, SignedAmount, TallyRef, VoucherId};
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    BaseVoucherKind, BillRefKind, Books, Group, Ledger, LedgerLine, TaxDetails, TaxLedgerKind,
    Voucher, VoucherMode, VoucherStatus, VoucherType,
};
use ledgerly_tally_xml::masters::{MasterRecord, RawElement, TallyMaster};
use ledgerly_tally_xml::vouchers::{RawNode, TBillAllocation, TLedgerEntry, TVoucher};

/// Something not written to the files, with why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    /// The object, for example `ledger 'Asha Traders'`.
    pub object: String,
    /// What was left out and why.
    pub reason: String,
}

/// The two documents' contents and what was left out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct XmlExport {
    /// Groups (parents first), voucher types and ledgers.
    pub masters: Vec<TallyMaster>,
    /// Vouchers in date order, then by id.
    pub vouchers: Vec<TVoucher>,
    /// Everything not written.
    pub left_out: Vec<LeftOut>,
}

/// The other program's name for a base voucher type, used as a voucher type's `PARENT`.
#[must_use]
pub fn base_type_name(kind: BaseVoucherKind) -> &'static str {
    match kind {
        BaseVoucherKind::Contra => "Contra",
        BaseVoucherKind::Payment => "Payment",
        BaseVoucherKind::Receipt => "Receipt",
        BaseVoucherKind::Journal => "Journal",
        BaseVoucherKind::Sales => "Sales",
        BaseVoucherKind::Purchase => "Purchase",
        BaseVoucherKind::CreditNote => "Credit Note",
        BaseVoucherKind::DebitNote => "Debit Note",
        BaseVoucherKind::Memorandum => "Memorandum",
        BaseVoucherKind::ReversingJournal => "Reversing Journal",
        BaseVoucherKind::ReceiptNote => "Receipt Note",
        BaseVoucherKind::DeliveryNote => "Delivery Note",
        BaseVoucherKind::RejectionIn => "Rejections In",
        BaseVoucherKind::RejectionOut => "Rejections Out",
        BaseVoucherKind::StockJournal => "Stock Journal",
        BaseVoucherKind::PhysicalStock => "Physical Stock",
        BaseVoucherKind::SalesOrder => "Sales Order",
        BaseVoucherKind::PurchaseOrder => "Purchase Order",
    }
}

pub(crate) fn leaf(name: &str, text: impl Into<String>) -> RawElement {
    RawElement {
        name: name.to_owned(),
        attributes: Vec::new(),
        text: text.into(),
        children: Vec::new(),
    }
}

pub(crate) fn node(name: &str, text: &str) -> RawNode {
    RawNode {
        name: name.to_owned(),
        attrs: Vec::new(),
        text: text.to_owned(),
        children: Vec::new(),
    }
}

pub(crate) fn yes_no(flag: bool) -> &'static str {
    if flag { "Yes" } else { "No" }
}

/// Rupees with two decimals, negative when `negative` and not zero.
fn rupees(negative: bool, magnitude: Paise) -> String {
    let m = magnitude.get().unsigned_abs();
    let sign = if negative && m != 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", m / 100, m % 100)
}

pub(crate) fn reference(tally: Option<&TallyRef>, kind: &str, id: u64) -> TallyRef {
    tally.cloned().unwrap_or_else(|| TallyRef {
        guid: format!("ledgerly-{kind}-{id}"),
        alter_id: None,
    })
}

pub(crate) fn record(
    tally: TallyRef,
    name: &str,
    parent: Option<String>,
    extra: Vec<RawElement>,
) -> MasterRecord {
    MasterRecord {
        tally_ref: tally,
        name: name.to_owned(),
        parent,
        attributes: vec![
            ("NAME".to_owned(), name.to_owned()),
            ("ACTION".to_owned(), "Create".to_owned()),
        ],
        extra,
    }
}

/// Groups ordered so that every parent comes before its children.
fn groups_parents_first(books: &Books) -> Vec<&Group> {
    let groups = &books.masters.groups;
    let depth = |g: &Group| {
        let mut d = 0usize;
        let mut cur = g.parent;
        while let Some(p) = cur {
            d = d.saturating_add(1);
            if d > groups.len() {
                break;
            }
            cur = groups.get(&p).and_then(|g| g.parent);
        }
        d
    };
    let mut out: Vec<&Group> = groups.values().collect();
    out.sort_by_key(|g| (depth(g), g.id));
    out
}

fn group_name(books: &Books, id: Option<ledgerly_core::GroupId>) -> Option<String> {
    id.and_then(|id| books.masters.groups.get(&id))
        .map(|g| g.name.clone())
}

/// Lists what a group holds that the form has no field for.
fn group_lost(g: &Group, left_out: &mut Vec<LeftOut>) {
    let object = format!("group '{}'", g.name);
    if g.parent.is_none() && g.reserved.is_none() {
        left_out.push(LeftOut {
            object: object.clone(),
            reason: "it is a primary group made here, whose nature the file import does not read: \
                     create it in the other company before importing, or it and the ledgers under \
                     it are refused there"
                .to_owned(),
        });
    }
    let mut lost = Vec::new();
    if !g.aliases.is_empty() {
        lost.push("aliases");
    }
    if g.ineligible_itc.is_some() {
        lost.push("the ineligible-ITC setting");
    }
    if !lost.is_empty() {
        left_out.push(LeftOut {
            object,
            reason: format!(
                "{} not exported: the import form has no field for them yet",
                lost.join(", ")
            ),
        });
    }
}

/// Lists what a voucher type holds that the form has no field for: its numbering and the other
/// settings, unless they are those every company starts with, and its voucher classes.
fn voucher_type_lost(books: &Books, t: &VoucherType, left_out: &mut Vec<LeftOut>) {
    let mut lost = Vec::new();
    let as_made = default_voucher_types().iter().any(|seed| {
        seed.name == t.name
            && seed.numbering == t.numbering
            && seed.abbreviation == t.abbreviation
            && seed.active == t.active
            && seed.print_after_save == t.print_after_save
            && seed.renumber == t.renumber
    });
    if !as_made {
        lost.push("numbering and other settings");
    }
    if books.masters.voucher_classes.contains_key(&t.id) {
        lost.push("voucher classes");
    }
    if !lost.is_empty() {
        left_out.push(LeftOut {
            object: format!("type of voucher '{}'", t.name),
            reason: format!(
                "{} not exported: the file import does not read them",
                lost.join(", ")
            ),
        });
    }
}

/// The tags an earlier import kept on the vouchers and this export does not write back, in one
/// entry: many vouchers carry the same few.
fn kept_tags_lost(books: &Books, left_out: &mut Vec<LeftOut>) {
    let written = |key: &str| {
        matches!(
            key,
            "@VCHTYPE"
                | "@ACTION"
                | "ISINVOICE"
                | "ISCANCELLED"
                | "ISOPTIONAL"
                | "ISPOSTDATED"
                | "VOUCHERNUMBER"
        ) || crate::kept_here::is_working(key)
    };
    let mut tags: BTreeSet<&str> = BTreeSet::new();
    let mut vouchers = 0usize;
    for v in books.vouchers.values() {
        let before = vouchers;
        for key in v.rare.extra.keys().filter(|k| !written(k)) {
            tags.insert(key);
            vouchers = before.saturating_add(1);
        }
    }
    if vouchers > 0 {
        let tags: Vec<&str> = tags.into_iter().collect();
        left_out.push(LeftOut {
            object: format!("details kept from an import on {vouchers} voucher(s)"),
            reason: format!("not exported: {}", tags.join(", ")),
        });
    }
}

fn ledger_master(books: &Books, l: &Ledger, left_out: &mut Vec<LeftOut>) -> TallyMaster {
    let object = format!("ledger '{}'", l.name);
    let mut lost = Vec::new();
    if l.party.is_some() {
        lost.push("party details (address, GSTIN, PAN)");
    }
    if l.bank.is_some() {
        lost.push("bank details");
    }
    let tax_tags = l.tax.and_then(tax_leaves);
    if l.tax.is_some() && tax_tags.is_none() {
        lost.push("tax details");
    }
    let gst_tags = match l.gst.as_ref().map(crate::file_export_gst::ledger_tags) {
        None => Vec::new(),
        Some(Ok(tags)) => tags,
        Some(Err(why)) => {
            lost.push(why);
            Vec::new()
        }
    };
    if !l.aliases.is_empty() {
        lost.push("aliases");
    }
    if books.masters.opening_bills.contains_key(&l.id) {
        lost.push("the bills its opening balance is made of (the balance is exported)");
    }
    if books.masters.credit_terms.contains_key(&l.id) {
        lost.push("credit limit");
    }
    if l.bill_wise.is_some_and(|b| b.default_credit_days.is_some()) {
        lost.push("default credit period");
    }
    if l.ineligible_itc.is_some() {
        lost.push("the ineligible-ITC setting");
    }
    if !l.closing_values.is_empty() {
        lost.push("closing stock values");
    }
    if books.masters.ledger_currencies.contains_key(&l.id) {
        lost.push("the foreign currency it is kept in (its base amounts are exported)");
    }
    if !lost.is_empty() {
        left_out.push(LeftOut {
            object: object.clone(),
            reason: format!(
                "{} not exported: the import form has no field for them yet",
                lost.join(", ")
            ),
        });
    }
    let mut extra = vec![
        leaf(
            "OPENINGBALANCE",
            rupees(l.opening.side == DrCr::Dr, l.opening.amount),
        ),
        leaf("ISBILLWISEON", yes_no(l.bill_wise.is_some())),
        leaf("ISCOSTCENTRESON", yes_no(l.cost_centres_applicable)),
    ];
    extra.extend(tax_tags.into_iter().flatten());
    extra.extend(gst_tags);
    TallyMaster::Ledger(record(
        reference(l.tally.as_ref(), "ledger", l.id.0),
        &l.name,
        group_name(books, l.group),
        extra,
    ))
}

/// The tags of a duty ledger: for GST, `TAXTYPE` GST, the head in the spellings captured from
/// TallyPrime 7.1 (`State Tax` and `UT Tax` rather than `SGST/UTGST`, so a ledger reads back as
/// the head it was; see `stock::ledger_tax` for the sources) and, when fixed, the rate; for TDS
/// and TCS, `TAXTYPE` `TDS` or `TCS` alone (round s86). `None` for other duties: the import form
/// has no field for them yet.
fn tax_leaves(tax: TaxDetails) -> Option<Vec<RawElement>> {
    let head = match tax.kind {
        TaxLedgerKind::Cgst => "CGST",
        TaxLedgerKind::Sgst => "State Tax",
        TaxLedgerKind::Utgst => "UT Tax",
        TaxLedgerKind::Igst => "IGST",
        TaxLedgerKind::Cess => "Cess",
        TaxLedgerKind::Tds => return Some(vec![leaf("TAXTYPE", "TDS")]),
        TaxLedgerKind::Tcs => return Some(vec![leaf("TAXTYPE", "TCS")]),
        TaxLedgerKind::Other => return None,
    };
    let mut out = vec![leaf("TAXTYPE", "GST"), leaf("GSTDUTYHEAD", head)];
    if let Some(rate) = tax.rate_percent {
        out.push(leaf("RATEOFTAXCALCULATION", rate.0.to_string()));
    }
    Some(out)
}

fn bill_type(kind: BillRefKind) -> &'static str {
    match kind {
        BillRefKind::New => "New Ref",
        BillRefKind::Against => "Agst Ref",
        BillRefKind::Advance => "Advance",
        BillRefKind::OnAccount => "On Account",
    }
}

/// A signed amount in the file's convention: a debit is negative.
fn file_signed(amount: SignedAmount) -> Paise {
    match amount.side {
        DrCr::Dr => Paise::new(amount.amount.get().saturating_neg()),
        DrCr::Cr => amount.amount,
    }
}

/// What a voucher holds that the import form has no field for.
fn voucher_details_lost(v: &Voucher) -> Vec<&'static str> {
    let mut lost = Vec::new();
    let mut kept = v
        .rare
        .extra
        .keys()
        .filter(|k| crate::kept_here::is_working(k));
    if kept.clone().any(|k| crate::kept_here::is_fact(k)) {
        lost.push("address of delivery, or the details of its advance");
    }
    if kept.any(|k| !crate::kept_here::is_fact(k)) {
        lost.push("the working kept with it (TDS, TCS, payroll, input credit or a challan)");
    }
    if v.rare.price_level.is_some() {
        lost.push("price level");
    }
    if !v.rare.additional_costs.is_empty() {
        lost.push("additional costs");
    }
    if v.rare.series.is_some() {
        lost.push("numbering series");
    }
    if v.gst.is_some() {
        lost.push("GST details (the tax amounts are on the ledger lines)");
    }
    if v.rare.supply_date.is_some() || v.rare.payment_date.is_some() {
        lost.push("supply or payment date");
    }
    if v.rare.acceptance_date.is_some() {
        lost.push("the day the bill's goods or services were accepted");
    }
    if !v.rare.forex.is_empty() {
        lost.push("amounts in a foreign currency (the base amounts are on the ledger lines)");
    }
    if v.rare.customer_debit_note {
        lost.push("that the debit note was raised on a customer");
    }
    if v.rare.ecommerce.is_some() {
        lost.push("the e-commerce operator of the sale");
    }
    if v.rare.delivery_purpose.is_some() {
        lost.push("what the goods of the delivery note move for");
    }
    lost
}

/// One ledger line of the file, adding to `lost` what the line holds that the form cannot carry.
fn ledger_entry(name: &str, line: &LedgerLine, lost: &mut Vec<&'static str>) -> TLedgerEntry {
    if !line.cost.is_empty() {
        lost.push("cost-centre allocations");
    }
    if line.rare.bank.is_some() {
        lost.push("bank allocations");
    }
    if line.rare.ineligible_itc.is_some() {
        lost.push("input credit marks");
    }
    if line
        .bills
        .iter()
        .any(|b| b.due_date.is_some() || b.credit_days.is_some())
    {
        lost.push("bill due dates");
    }
    TLedgerEntry {
        ledger_name: name.to_owned(),
        side: line.amount.side,
        amount: line.amount.amount,
        is_deemed_positive: Some(line.amount.side == DrCr::Dr),
        bill_allocations: line
            .bills
            .iter()
            .map(|b| TBillAllocation {
                name: b.name.clone(),
                bill_type: Some(bill_type(b.kind).to_owned()),
                amount: file_signed(b.amount),
                extra: Vec::new(),
            })
            .collect(),
        extra: Vec::new(),
    }
}

fn voucher_out(
    books: &Books,
    v: &Voucher,
    identity: Option<&String>,
    batches: &mut WrittenBatches,
    left_out: &mut Vec<LeftOut>,
) -> Option<TVoucher> {
    let type_name = books
        .masters
        .voucher_types
        .get(&v.type_id)
        .map(|t| t.name.clone());
    let object = format!(
        "voucher {} of {}",
        v.number.as_deref().unwrap_or("(no number)"),
        v.date
    );
    let Some(type_name) = type_name else {
        left_out.push(LeftOut {
            object,
            reason: format!("its voucher type {} is not in the books", v.type_id.0),
        });
        return None;
    };
    let inventory_entries = match crate::file_export_journal::entries(books, v, batches) {
        Ok(entries) => entries,
        Err(reason) => {
            let whole = "the whole voucher is left out so no figure is half-exported";
            left_out.push(LeftOut {
                object,
                reason: format!("{reason}; {whole}"),
            });
            return None;
        }
    };
    let mut lost = voucher_details_lost(v);
    let mut ledger_entries = Vec::with_capacity(v.ledger_lines.len());
    for line in &v.ledger_lines {
        let Some(ledger) = books.masters.ledgers.get(&line.ledger) else {
            left_out.push(LeftOut {
                object,
                reason: format!("its ledger {} is not in the books", line.ledger.0),
            });
            return None;
        };
        ledger_entries.push(ledger_entry(&ledger.name, line, &mut lost));
    }
    lost.sort_unstable();
    lost.dedup();
    if !lost.is_empty() {
        left_out.push(LeftOut {
            object: object.clone(),
            reason: format!(
                "{} not exported: the import form has no field for them yet",
                lost.join(", ")
            ),
        });
    }
    let guid = v
        .tally
        .as_ref()
        .map(|t| t.guid.clone())
        .or_else(|| identity.cloned());
    let party = v
        .party
        .and_then(|p| books.masters.ledgers.get(&p))
        .map(|l| l.name.clone());
    let flag = |status: VoucherStatus| yes_no(v.status == status);
    Some(TVoucher {
        guid,
        alter_id: v.tally.as_ref().and_then(|t| t.alter_id),
        voucher_type: type_name.clone(),
        date: v.date,
        number: v.number.as_deref().map(str::to_owned),
        party,
        narration: (!v.narration.is_empty()).then(|| v.narration.to_string()),
        attrs: vec![
            ("VCHTYPE".to_owned(), type_name),
            ("ACTION".to_owned(), "Create".to_owned()),
        ],
        ledger_entries,
        inventory_entries,
        extra: voucher_flags(v, &flag),
    })
}

/// The voucher's flags, then its place of supply, reference, reference date and reverse-charge
/// mark where it has them (round s79: the import reads these four back), and which of the
/// company's GSTINs it records (round s110).
fn voucher_flags(v: &Voucher, flag: &dyn Fn(VoucherStatus) -> &'static str) -> Vec<RawNode> {
    let mut out = vec![
        node(
            "ISINVOICE",
            yes_no(matches!(
                v.mode,
                VoucherMode::AccountingInvoice | VoucherMode::ItemInvoice
            )),
        ),
        node("ISCANCELLED", flag(VoucherStatus::Cancelled)),
        node("ISOPTIONAL", flag(VoucherStatus::Optional)),
        node("ISPOSTDATED", flag(VoucherStatus::PostDated)),
    ];
    if let Some(state) = v.place_of_supply {
        out.push(node("PLACEOFSUPPLY", state.name()));
    }
    if let Some(reference) = &v.reference {
        out.push(node("REFERENCE", reference));
    }
    if let Some(date) = v.reference_date {
        let text = format!(
            "{:04}{:02}{:02}",
            date.year(),
            u8::from(date.month()),
            date.day()
        );
        out.push(node("REFERENCEDATE", &text));
    }
    if v.reverse_charge {
        out.push(node("GSTOVRDNISREVCHARGEAPPL", "Yes"));
    }
    if let Some(own) = &v.rare.gst_registration {
        out.push(node(crate::own_gstin::OWN_GSTIN_TAG, own.as_str()));
    }
    out
}

/// [`export_books_as`] with no identity for the vouchers entered here.
#[must_use]
pub fn export_books(books: &Books) -> XmlExport {
    export_books_as(books, &BTreeMap::new())
}

/// The masters and vouchers of `books` in the import form, and what was left out. A voucher that
/// came from no other program is written with its identity in `identities`.
#[must_use]
pub fn export_books_as(books: &Books, identities: &BTreeMap<VoucherId, String>) -> XmlExport {
    let mut out = XmlExport::default();
    let m = &books.masters;
    for g in groups_parents_first(books) {
        out.masters.push(TallyMaster::Group(record(
            reference(g.tally.as_ref(), "group", g.id.0),
            &g.name,
            group_name(books, g.parent),
            Vec::new(),
        )));
    }
    for g in m.groups.values() {
        group_lost(g, &mut out.left_out);
    }
    for t in m.voucher_types.values() {
        voucher_type_lost(books, t, &mut out.left_out);
        out.masters.push(TallyMaster::VoucherType(record(
            reference(t.tally.as_ref(), "vouchertype", t.id.0),
            &t.name,
            Some(base_type_name(t.base).to_owned()),
            Vec::new(),
        )));
    }
    for l in m.ledgers.values() {
        let ledger = ledger_master(books, l, &mut out.left_out);
        out.masters.push(ledger);
    }
    crate::file_export_stock::inventory_masters(books, &mut out.masters, &mut out.left_out);
    let not_read = [
        ("cost category", m.cost_categories.len()),
        ("cost centre", m.cost_centres.len()),
        ("currency", m.currencies.len()),
    ];
    for (kind, n) in not_read {
        if n > 0 {
            out.left_out.push(LeftOut {
                object: format!("{n} {kind} master(s)"),
                reason: "the file import does not read this kind of master back yet (pending)"
                    .to_owned(),
            });
        }
    }
    let mut vouchers: Vec<&Voucher> = books.vouchers.values().collect();
    vouchers.sort_by_key(|v| (v.date, v.id));
    let mut batches = WrittenBatches::of_openings(m);
    for v in vouchers {
        let identity = identities.get(&v.id);
        if let Some(t) = voucher_out(books, v, identity, &mut batches, &mut out.left_out) {
            out.vouchers.push(t);
        }
    }
    batches.left_out(m, &mut out.left_out);
    kept_tags_lost(books, &mut out.left_out);
    out
}
