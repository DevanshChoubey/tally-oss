//! Round s105: a debit note raised on a customer's invoice (CGST Act s.34(3)).
//!
//! Provenance: `derived`, from the sources read on 2026-12-20.
//! * CGST Act s.34(4): the note is declared "in the return for the month during which such debit
//!   note has been issued", so a note dated in November is in November's returns and not in
//!   October's, whatever the date of its invoice (<https://cbic-gst.gov.in/hindi/CGST-bill-e.html>).
//! * GSTN manual, GSTR-1 Table 9B: a CDNR note has a Note Type Debit (6.7); a CDNUR note has the
//!   Type B2CL, a Note Type Debit (7.8) and an inter-State place of supply (7.9)
//!   (<https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm>).
//! * GSTR-3B help: 3.1(a) is filled from GSTR-1 tables including 9B, which carries credit and
//!   debit notes (<https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm>).
//! * The product's page on a post-sale price rise: a debit note, original invoice number and date,
//!   quantity and rate left blank, the party debited
//!   (<https://help.tallysolutions.com/debit-note-post-sales-price-hike/>).
//!
//! The working by hand. The Widget is taxed at 18 per cent. The sale `INV/0001` of 10 Widgets for
//! Rs 10,000.00 on 5 October 2026 carries tax of 10,000.00 x 18 / 100 = 1,800.00. The debit note
//! `DN/0001` of 10 November 2026 raises the taxable value by Rs 1,000.00: tax 1,000.00 x 18 / 100 =
//! 180.00, so the note is worth 1,180.00 and the customer is debited 1,180.00. Intra-State the tax
//! is CGST 90.00 and SGST 90.00; inter-State it is IGST 180.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Bucket, Command};
use ledgerly_core::{
    Decimal, LedgerId, Outcome, Paise, Period, Qty, Rate, SignedAmount, StockItemId, VoucherId,
};
use ledgerly_gst_formats::gstr1::{
    CdnurType, DocIssue, DocRange, DocType, ItemTax, LineItem, NoteKind,
};
use ledgerly_model::{
    Address, BaseVoucherKind, GodownAllocation, InventoryLine, PartyDetails, RegistrationType,
    ReservedGroup, Voucher, VoucherMode,
};
use s23_fixture::{
    COMPANY, KA_BUYER, MAIN, MH_BUYER, SALES, SUPPLIER, UNIT, company_file, gstin_of, invoice,
    note_of, ok, plain, save_note, state, widget,
};
use time::macros::date;

const UNREGISTERED: LedgerId = LedgerId(40);

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

/// Posts a sale of 10 Widgets for `amount` paise on 5 October 2026 as voucher `id`.
fn post_sale(api: &mut Api, id: u64, number: &str, party: LedgerId, pos: u8, amount: i64) {
    let mut sale = note_of(BaseVoucherKind::Sales, party, Some(pos), 10, amount);
    sale.id = VoucherId(id);
    let _ = save_note(api, number, sale);
}

/// A price-rise line: no quantity and no rate, an amount only (the product's page).
fn rise_lines(item: StockItemId, amount: i64) -> Vec<InventoryLine> {
    vec![InventoryLine {
        refs: ledgerly_model::LineRefs::default(),
        item,
        qty: Qty(Decimal::ZERO),
        unit: UNIT,
        rate: Rate(Decimal::ZERO),
        discount_percent: None,
        amount: Paise::new(amount),
        ledger: Some(SALES),
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty: Qty(Decimal::ZERO),
            amount: Paise::new(amount),
        }],
    }]
}

/// A debit note raised on `party`'s invoice `INV/0001` of 5 October, dated 10 November 2026, that
/// raises the taxable value by `amount` paise, as voucher 2.
fn customer_note(party: LedgerId, pos: u8, amount: i64) -> Voucher {
    let base = invoice(
        BaseVoucherKind::DebitNote,
        VoucherMode::ItemInvoice,
        party,
        Some(pos),
        Vec::new(),
    );
    let mut note = Voucher {
        id: VoucherId(2),
        date: date!(2026 - 11 - 10),
        reference: Some("INV/0001".into()),
        reference_date: Some(date!(2026 - 10 - 05)),
        inventory_lines: rise_lines(s23_fixture::ITEM, amount).into(),
        ..base
    };
    note.rare.customer_debit_note = true;
    note
}

/// Posts `draft` with its engine-built tax as the screen does, and gives the stored voucher.
fn post(api: &mut Api, number: &str, draft: Voucher) -> Voucher {
    let built = ok(api.invoice_gst(&draft));
    let mut v = draft;
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    v.number = Some(number.to_owned().into());
    ok(api.execute(Command::PostVoucher(v))).posted.unwrap()
}

fn rate_row(taxable: i64, tax: ItemTax) -> LineItem {
    LineItem {
        rate: Rate(Decimal::from(18)),
        taxable: Paise::new(taxable),
        tax,
        cess: Paise::ZERO,
    }
}

fn run(number: &str) -> Vec<DocIssue> {
    vec![DocIssue {
        doc_type: DocType::DebitNote,
        ranges: vec![DocRange {
            from: number.to_owned(),
            to: number.to_owned(),
            total: 1,
            cancelled: 0,
        }],
    }]
}

// derived: intra-State. The customer is debited 1,180.00, sales credited 1,000.00, CGST and SGST
// credited 90.00 each; the note is a CDNR note of type Debit in November's GSTR-1 and not in
// October's; GSTR-3B of November adds taxable value 1,000.00 with CGST and SGST 90.00 each to
// 3.1(a), and October's holds the invoice alone.
#[test]
fn an_intra_state_note_is_in_the_return_of_its_own_month() {
    let (_dir, mut api) = company_file();
    post_sale(&mut api, 1, "INV/0001", KA_BUYER, 29, 1_000_000);
    let posted = post(&mut api, "DN/0001", customer_note(KA_BUYER, 29, 100_000));
    let party_line = posted
        .ledger_lines
        .iter()
        .find(|l| l.ledger == KA_BUYER)
        .unwrap();
    assert_eq!(party_line.amount, SignedAmount::dr(Paise::new(118_000)));
    let sales_line = posted
        .ledger_lines
        .iter()
        .find(|l| l.ledger == SALES)
        .unwrap();
    assert_eq!(sales_line.amount, SignedAmount::cr(Paise::new(100_000)));
    let gstin = gstin_of(COMPANY);
    let nov = ok(api.gstr1(&gstin, november()));
    assert_eq!(nov.gstr1.cdnr.len(), 1);
    let note = &nov.gstr1.cdnr[0].notes[0];
    assert_eq!(note.kind, NoteKind::Debit);
    assert_eq!(note.num, "DN/0001");
    assert_eq!(note.value, Paise::new(118_000));
    assert_eq!(
        note.items,
        vec![rate_row(
            100_000,
            ItemTax::CgstSgst {
                cgst: Paise::new(9_000),
                sgst: Paise::new(9_000)
            }
        )]
    );
    assert_eq!(nov.gstr1.doc_issue, run("DN/0001"));
    assert_eq!(nov.table13_notes, Vec::<String>::new());
    let oct = ok(api.gstr1(&gstin, october()));
    assert!(oct.gstr1.cdnr.is_empty(), "{:?}", oct.gstr1.cdnr);
    assert!(
        oct.gstr1
            .doc_issue
            .iter()
            .all(|d| d.doc_type != DocType::DebitNote)
    );
    let three_b = ok(api.gstr3b(&gstin, november()));
    assert_eq!(three_b.outward_taxable_value, Paise::new(100_000));
    assert_eq!(three_b.outward_tax.central, Paise::new(9_000));
    assert_eq!(three_b.outward_tax.state_ut, Paise::new(9_000));
    assert_eq!(three_b.outward_tax.integrated, Paise::ZERO);
    assert_eq!(three_b.outward_vouchers, vec![VoucherId(2)]);
    let three_b_oct = ok(api.gstr3b(&gstin, october()));
    assert_eq!(three_b_oct.outward_taxable_value, Paise::new(1_000_000));
}

// derived (changed in round s110, when a source for Table 12 was found): the HSN rows are net of
// notes, so the debit note adds its value and tax and, as a price rise, no quantity. November holds
// the note alone: HSN 8501 at 18 per cent, quantity 0, taxable 1,000.00, CGST and SGST 90.00 each,
// value 1,180.00, in the B2B tab (a registered buyer). The return is complete and its JSON is made.
#[test]
fn table_12_takes_the_note() {
    let (_dir, mut api) = company_file();
    post_sale(&mut api, 1, "INV/0001", KA_BUYER, 29, 1_000_000);
    let _ = post(&mut api, "DN/0001", customer_note(KA_BUYER, 29, 100_000));
    let gstin = gstin_of(COMPANY);
    let nov = ok(api.gstr1(&gstin, november()));
    let entry = nov
        .buckets
        .iter()
        .find(|b| b.voucher == VoucherId(2))
        .unwrap();
    assert_eq!(entry.bucket, Bucket::Ready, "{entry:?}");
    assert!(nov.is_complete());
    let split = ok(api.gstr1_hsn_split(&gstin, november()));
    assert!(split.b2c.is_empty() && split.b2b_gaps.is_empty());
    assert_eq!(split.b2b.len(), 1);
    let row = &split.b2b[0];
    assert_eq!(row.hsn.as_str(), "8501");
    assert_eq!(row.qty, Qty(Decimal::ZERO));
    assert_eq!(row.taxable, Paise::new(100_000));
    assert_eq!(row.cgst, Paise::new(9_000));
    assert_eq!(row.sgst, Paise::new(9_000));
    assert_eq!(row.value, Paise::new(118_000));
    let json = ok(api.gstr1_json(&gstin, november()));
    assert!(json.contains("DN/0001"), "{json}");
}

// derived: inter-State, the Maharashtra buyer: IGST 180.00 on a taxable 1,000.00, note value
// 1,180.00, a CDNR note of type Debit with IGST, and GSTR-3B 3.1(a) takes IGST 180.00.
#[test]
fn an_inter_state_note_carries_integrated_tax() {
    let (_dir, mut api) = company_file();
    post_sale(&mut api, 1, "INV/0001", MH_BUYER, 27, 1_000_000);
    let _ = post(&mut api, "DN/0001", customer_note(MH_BUYER, 27, 100_000));
    let gstin = gstin_of(COMPANY);
    let nov = ok(api.gstr1(&gstin, november()));
    let note = &nov.gstr1.cdnr[0].notes[0];
    assert_eq!(note.kind, NoteKind::Debit);
    assert_eq!(note.value, Paise::new(118_000));
    assert_eq!(
        note.items,
        vec![rate_row(100_000, ItemTax::Igst(Paise::new(18_000)))]
    );
    let three_b = ok(api.gstr3b(&gstin, november()));
    assert_eq!(three_b.outward_taxable_value, Paise::new(100_000));
    assert_eq!(three_b.outward_tax.integrated, Paise::new(18_000));
    assert_eq!(three_b.outward_tax.central, Paise::ZERO);
}

// derived: an unregistered buyer in Maharashtra, an invoice of 1,20,000.00 + 18 per cent =
// 1,41,600.00, above the Rs 1,00,000 limit, so it is a B2CL invoice. Its debit note is a CDNUR
// note of type B2CL, place of supply 27, Note Type Debit (manual 7.4, 7.8, 7.9), IGST 180.00.
#[test]
fn a_note_to_an_unregistered_buyer_on_a_large_invoice_is_a_cdnur_note() {
    let (_dir, mut api) = company_file();
    let buyer = ledgerly_model::Ledger {
        party: Some(PartyDetails {
            registration: RegistrationType::Unregistered,
            gstin: None,
            pan: None,
            state: Some(state(27)),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..plain(UNREGISTERED, "Walk-in", ReservedGroup::SundryDebtors)
    };
    ok(api.execute(Command::CreateLedger(buyer)));
    post_sale(&mut api, 1, "INV/0001", UNREGISTERED, 27, 12_000_000);
    let _ = post(
        &mut api,
        "DN/0001",
        customer_note(UNREGISTERED, 27, 100_000),
    );
    let nov = ok(api.gstr1(&gstin_of(COMPANY), november()));
    assert_eq!(nov.gstr1.cdnur.len(), 1);
    let note = &nov.gstr1.cdnur[0];
    assert_eq!(note.kind, NoteKind::Debit);
    assert_eq!(note.ur_type, CdnurType::B2cl { pos: state(27) });
    assert_eq!(note.value, Paise::new(118_000));
    assert_eq!(
        note.items,
        vec![rate_row(100_000, ItemTax::Igst(Paise::new(18_000)))]
    );
}

// derived: a purchase return (a debit note to the supplier, not stated as a customer's) stays
// where it was: in neither GSTR-1 table 9B nor GSTR-3B 3.1(a), and it is named under Table 13.
// The purchase of 5,000.00 carries CGST 450.00; the return of 500.00 takes 45.00 off it: 405.00.
#[test]
fn a_purchase_return_is_unchanged() {
    let (_dir, mut api) = company_file();
    post_sale(&mut api, 1, "INV/0001", KA_BUYER, 29, 1_000_000);
    let supplied = |base: BaseVoucherKind, qty: i64, amount: i64| Voucher {
        reference: Some("B-1".into()),
        reference_date: Some(date!(2026 - 10 - 05)),
        inventory_lines: s23_fixture::items(qty, amount, s23_fixture::PURCHASE).into(),
        ..invoice(
            base,
            VoucherMode::ItemInvoice,
            SUPPLIER,
            Some(29),
            Vec::new(),
        )
    };
    s23_fixture::classify_purchases(&mut api);
    let mut bought = supplied(BaseVoucherKind::Purchase, 10, 500_000);
    bought.id = VoucherId(3);
    let _ = post(&mut api, "PB/0001", bought);
    let mut ret = supplied(BaseVoucherKind::DebitNote, 1, 50_000);
    ret.id = VoucherId(2);
    ret.date = date!(2026 - 10 - 20);
    let _ = post(&mut api, "DN/0001", ret);
    let gstin = gstin_of(COMPANY);
    let oct = ok(api.gstr1(&gstin, october()));
    assert_eq!(
        oct.gstr1.cdnr,
        [] as [ledgerly_gst_formats::gstr1::CdnrParty; 0]
    );
    assert_eq!(
        oct.gstr1.cdnur,
        [] as [ledgerly_gst_formats::gstr1::CdnurNote; 0]
    );
    assert!(
        oct.gstr1
            .doc_issue
            .iter()
            .all(|d| d.doc_type != DocType::DebitNote)
    );
    assert_eq!(oct.table13_notes.len(), 1);
    let three_b = ok(api.gstr3b(&gstin, october()));
    assert_eq!(three_b.outward_taxable_value, Paise::new(1_000_000));
    assert_eq!(three_b.itc_all_other.central, Paise::new(40_500));
}

fn s23_line(ledger: LedgerId, amount: SignedAmount) -> ledgerly_model::LedgerLine {
    ledgerly_model::LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

// derived: a note that names no invoice cannot be tied to one, so it is held back from GSTR-1 and
// GSTR-3B of its month, naming the note; October's figures are untouched.
#[test]
fn a_note_with_no_invoice_is_refused_in_both_returns() {
    let (_dir, mut api) = company_file();
    post_sale(&mut api, 1, "INV/0001", KA_BUYER, 29, 1_000_000);
    let mut draft = customer_note(KA_BUYER, 29, 100_000);
    draft.reference = None;
    draft.reference_date = None;
    let _ = post(&mut api, "DN/0001", draft);
    let gstin = gstin_of(COMPANY);
    let nov = ok(api.gstr1(&gstin, november()));
    let entry = nov
        .buckets
        .iter()
        .find(|b| b.voucher == VoucherId(2))
        .unwrap();
    assert_eq!(entry.bucket, Bucket::NeedsCorrection);
    assert!(!entry.in_tables);
    let reason = entry.reason.as_deref().unwrap();
    assert!(reason.contains("debit note DN/0001"), "{reason}");
    assert!(reason.contains("names no original invoice"), "{reason}");
    assert_eq!(
        nov.gstr1.cdnr,
        [] as [ledgerly_gst_formats::gstr1::CdnrParty; 0]
    );
    match api.gstr3b(&gstin, november()).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("DN/0001"), "{}", u.reason),
        other @ Outcome::Value(_) => panic!("expected a refusal, got {other:?}"),
    }
    let three_b_oct = ok(api.gstr3b(&gstin, october()));
    assert_eq!(three_b_oct.outward_taxable_value, Paise::new(1_000_000));
}

// derived: the invoice was taxed at 18 per cent; a note on a Gadget taxed at 5 per cent names a
// rate the invoice did not have, so it is refused rather than reported at either rate.
#[test]
fn a_rate_that_changed_since_the_invoice_is_refused() {
    let (_dir, mut api) = company_file();
    let mut gadget = widget();
    gadget.id = StockItemId(2);
    gadget.name = "Gadget".to_owned();
    gadget.gst_history[0].rate_percent = Some(Rate(Decimal::from(5)));
    ok(api.execute(Command::CreateStockItem(gadget)));
    post_sale(&mut api, 1, "INV/0001", KA_BUYER, 29, 1_000_000);
    let mut draft = customer_note(KA_BUYER, 29, 100_000);
    draft.inventory_lines = rise_lines(StockItemId(2), 100_000).into();
    let _ = post(&mut api, "DN/0001", draft);
    let nov = ok(api.gstr1(&gstin_of(COMPANY), november()));
    let entry = nov
        .buckets
        .iter()
        .find(|b| b.voucher == VoucherId(2))
        .unwrap();
    assert_eq!(entry.bucket, Bucket::NeedsCorrection);
    assert!(!entry.in_tables);
    let reason = entry.reason.as_deref().unwrap();
    assert!(reason.contains("debit note DN/0001"), "{reason}");
    assert!(reason.contains("rate changed"), "{reason}");
}

// derived: the product's page says "Do not specify Quantity and Rate", so a quantity on a note
// raised on a customer is refused on saving; a price rise moves no stock.
#[test]
fn a_quantity_on_the_note_is_refused() {
    let (_dir, mut api) = company_file();
    post_sale(&mut api, 1, "INV/0001", KA_BUYER, 29, 1_000_000);
    let mut draft = customer_note(KA_BUYER, 29, 100_000);
    draft.inventory_lines = s23_fixture::items(2, 100_000, SALES).into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines.into();
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some("DN/0001".into());
    let out = api.execute(Command::PostVoucher(draft));
    assert!(format!("{out:?}").contains("moves no stock"), "{out:?}");
}

// derived: the stated fact belongs to a debit note alone, so a sale carrying it is refused.
#[test]
fn only_a_debit_note_can_carry_the_fact() {
    let (_dir, mut api) = company_file();
    let mut sale = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000);
    sale.rare.customer_debit_note = true;
    let built = ok(api.invoice_gst(&sale));
    sale.ledger_lines = built.ledger_lines.into();
    sale.gst = Some(Box::new(built.stored));
    sale.number = Some("INV/0001".into());
    let out = api.execute(Command::PostVoucher(sale));
    assert!(
        format!("{out:?}").contains("only a debit note can be raised"),
        "{out:?}"
    );
}

// derived: the party's credit side is not the fact: a debit note to a party that is also a
// customer, with no stated fact, is still a purchase return (the party alone decides nothing).
#[test]
fn a_customer_party_alone_does_not_make_a_note_outward() {
    let (_dir, mut api) = company_file();
    post_sale(&mut api, 1, "INV/0001", KA_BUYER, 29, 1_000_000);
    let mut ret = invoice(
        BaseVoucherKind::DebitNote,
        VoucherMode::AsVoucher,
        KA_BUYER,
        Some(29),
        vec![
            s23_line(KA_BUYER, SignedAmount::dr(Paise::new(50_000))),
            s23_line(s23_fixture::PURCHASE, SignedAmount::cr(Paise::new(50_000))),
        ],
    );
    ret.id = VoucherId(2);
    ret.date = date!(2026 - 11 - 10);
    ret.number = Some("DN/0001".into());
    ret.reference = Some("INV/0001".into());
    let _ = ok(api.execute(Command::PostVoucher(ret)));
    let nov = ok(api.gstr1(&gstin_of(COMPANY), november()));
    assert_eq!(
        nov.gstr1.cdnr,
        [] as [ledgerly_gst_formats::gstr1::CdnrParty; 0]
    );
    assert_eq!(nov.table13_notes.len(), 1);
}

// derived: a credit note of 2,000.00 (tax 360.00) and a debit note of 1,000.00 (tax 180.00) in one
// month are two rows of Table 9B. One lowers the tax and one raises it, so no row says 3,000.00.
#[test]
fn credit_and_debit_notes_of_one_month_are_summed_apart() {
    let (_dir, mut api) = company_file();
    post_sale(&mut api, 1, "INV/0001", KA_BUYER, 29, 1_000_000);
    let _ = post(&mut api, "DN/0001", customer_note(KA_BUYER, 29, 100_000));
    let mut credit = note_of(BaseVoucherKind::CreditNote, KA_BUYER, Some(29), 2, 200_000);
    credit.id = VoucherId(3);
    credit.date = date!(2026 - 11 - 12);
    credit.reference = Some("INV/0001".into());
    credit.reference_date = Some(date!(2026 - 10 - 05));
    let _ = save_note(&mut api, "CN/0001", credit);
    let nov = ok(api.gstr1(&gstin_of(COMPANY), november()));
    let rows: Vec<_> = nov
        .sections()
        .unwrap()
        .into_iter()
        .filter(|s| s.code == "9B")
        .map(|s| (s.name, s.records, s.taxable, s.tax))
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                "Credit notes",
                1,
                Some(Paise::new(200_000)),
                Some(Paise::new(36_000))
            ),
            (
                "Debit notes",
                1,
                Some(Paise::new(100_000)),
                Some(Paise::new(18_000))
            ),
        ]
    );
}
