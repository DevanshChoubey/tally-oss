//! Round s90: the vouchers whose Table 13 row the books cannot tell are named, not guessed.
//!
//! Provenance: `derived`.
//! * The form's Table 13 rows are: 1 invoices for outward supply, 2 inward supply from an
//!   unregistered person, 3 revised invoice, 4 debit note, 5 credit note, 6 receipt voucher, 7
//!   payment voucher, 8 refund voucher, 9 delivery challan for job work, 10 for supply on
//!   approval, 11 in case of liquid gas, 12 other than by way of supply (CGST Rules, Part B
//!   forms, GSTR-1, read 2026-12-20, through the copy at img-www.gstzen.in).
//! * A delivery note is a challan (rows 9 to 12); one that records no purpose (round s94) is in
//!   no row and is named. A debit note voucher is the purchase-side
//!   document of these books (its party is the supplier), so it is not a debit note issued to a
//!   customer (row 4); none is counted and each is named.
//! * A sales invoice `INV/0001` is one run of one: total 1, cancelled 0.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command, Gstr1Return};
use ledgerly_core::{LedgerId, Paise, Period, SignedAmount, VoucherId};
use ledgerly_gst_formats::gstr1::{DocIssue, DocRange, DocType};
use ledgerly_model::{BaseVoucherKind, LedgerLine, Voucher, VoucherMode};
use s23_fixture::{
    COMPANY, KA_BUYER, PURCHASE, SUPPLIER, company_file, gstin_of, invoice, items, note_of, ok,
    save_note,
};
use time::macros::date;

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

/// The return of October 2026.
fn october_return(api: &Api) -> Gstr1Return {
    ok(api.gstr1(&gstin_of(COMPANY), october()))
}

/// The one run the sales invoice makes.
fn invoice_run() -> Vec<DocIssue> {
    vec![DocIssue {
        doc_type: DocType::OutwardInvoice,
        ranges: vec![DocRange {
            from: "INV/0001".to_owned(),
            to: "INV/0001".to_owned(),
            total: 1,
            cancelled: 0,
        }],
    }]
}

/// Posts a sale of 10 Widgets for 10,000.00 as voucher 1, number `INV/0001`.
fn post_sale(api: &mut Api) {
    let mut sale = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000);
    sale.id = VoucherId(1);
    let _ = save_note(api, "INV/0001", sale);
}

/// One line of an entry kept in ledgers only.
fn ledger_line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

/// Posts a debit note of 10,000.00 against `party` as voucher `id`, with no items.
fn post_debit_note(api: &mut Api, id: u64, number: &str, party: LedgerId) {
    let amount = Paise::new(1_000_000);
    let mut note = invoice(
        BaseVoucherKind::DebitNote,
        VoucherMode::AsVoucher,
        party,
        Some(29),
        vec![
            ledger_line(party, SignedAmount::dr(amount)),
            ledger_line(PURCHASE, SignedAmount::cr(amount)),
        ],
    );
    note.id = VoucherId(id);
    note.number = Some(number.to_owned().into());
    let _ = ok(api.execute(Command::PostVoucher(note)));
}

/// Posts a delivery note as voucher `id`, with no tax lines.
fn post_delivery_note(api: &mut Api, id: u64, number: &str) {
    let mut v: Voucher = note_of(
        BaseVoucherKind::DeliveryNote,
        KA_BUYER,
        Some(29),
        10,
        1_000_000,
    );
    v.id = VoucherId(id);
    v.number = Some(number.to_owned().into());
    let _ = ok(api.execute(Command::PostVoucher(v)));
}

// derived: no recipient's invoice, payment voucher, debit note or delivery note is in the books,
// so Table 13 is the sales invoice's run alone, as before this round, and nothing is named.
#[test]
fn books_with_none_of_these_give_the_table_as_before() {
    let (_dir, mut api) = company_file();
    post_sale(&mut api);
    let ret = october_return(&api);
    assert_eq!(ret.gstr1.doc_issue, invoice_run());
    assert_eq!(ret.table13_notes, Vec::<String>::new());
}

// derived: a debit note to a supplier and one in the name of a customer are both debit note
// vouchers of the purchase side, which the books cannot tell from a debit note issued to a
// customer, so neither is counted in row 4 and both are named.
#[test]
fn debit_notes_are_named_and_not_counted() {
    let (_dir, mut api) = company_file();
    post_sale(&mut api);
    post_debit_note(&mut api, 2, "DN/0001", SUPPLIER);
    post_debit_note(&mut api, 3, "DN/0002", KA_BUYER);
    let ret = october_return(&api);
    assert_eq!(ret.gstr1.doc_issue, invoice_run());
    assert_eq!(ret.table13_notes.len(), 1);
    let note = &ret.table13_notes[0];
    assert!(note.contains("DN/0001, DN/0002"), "{note}");
    assert!(note.contains("Debit Note"), "{note}");
}

// derived (round s96): a debit note with items (a purchase return) is in the books beside the sale.
// It moves goods back to the supplier, not the sale's figures, so the return is still the sale's
// run alone and the note is named, as a debit note without items is (CI of 2026-12-20 showed the
// return refusing every figure here).
#[test]
fn a_debit_note_with_items_does_not_refuse_the_return() {
    let (_dir, mut api) = company_file();
    post_sale(&mut api);
    let note = invoice(
        BaseVoucherKind::DebitNote,
        VoucherMode::ItemInvoice,
        SUPPLIER,
        Some(29),
        Vec::new(),
    );
    let note = Voucher {
        id: VoucherId(2),
        inventory_lines: items(2, 200_000, PURCHASE).into(),
        ..note
    };
    let _ = save_note(&mut api, "DN/0001", note);
    let ret = october_return(&api);
    assert_eq!(ret.gstr1.doc_issue, invoice_run());
    assert_eq!(ret.table13_notes.len(), 1);
    assert!(
        ret.table13_notes[0].contains("DN/0001"),
        "{:?}",
        ret.table13_notes
    );
}

// derived: seven notes are counted, the first five numbers are listed and two are left.
#[test]
fn a_long_list_of_notes_is_shortened_and_still_counted() {
    let (_dir, mut api) = company_file();
    for n in 1..=7_u64 {
        post_delivery_note(&mut api, n, &format!("DL/000{n}"));
    }
    let ret = october_return(&api);
    assert_eq!(ret.table13_notes.len(), 1);
    let note = &ret.table13_notes[0];
    let want = "7 delivery notes (DL/0001, DL/0002, DL/0003, DL/0004, DL/0005 and 2 more) are not";
    assert!(note.starts_with(want), "{note}");
}

// derived: these notes were posted with no purpose (round s94 records one, tested in
// `s94_delivery_note_purpose.rs`), so nothing says which row they belong to: each is named and
// no challan row (9 to 12) is written for it.
#[test]
fn delivery_notes_are_named_and_not_put_in_a_challan_row() {
    let (_dir, mut api) = company_file();
    post_sale(&mut api);
    post_delivery_note(&mut api, 2, "DL/0001");
    post_delivery_note(&mut api, 3, "DL/0002");
    let ret = october_return(&api);
    assert_eq!(ret.gstr1.doc_issue, invoice_run());
    assert_eq!(ret.table13_notes.len(), 1);
    let note = &ret.table13_notes[0];
    assert!(note.contains("DL/0001, DL/0002"), "{note}");
    assert!(note.contains("delivery challan"), "{note}");
    let sections = ret.sections().unwrap();
    let table13 = sections.iter().find(|s| s.code == "13").unwrap();
    assert_eq!(table13.note.as_deref(), Some(note.as_str()));
}
