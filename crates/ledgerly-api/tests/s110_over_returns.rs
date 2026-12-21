//! Round s110: no more goods can be returned than went out.
//!
//! Sources: the receipt note page (<https://help.tallysolutions.com/receipt-note/>, read
//! 2026-12-21: a rejection out is recorded "after recording a Receipt Note" and "the details
//! recorded in the Receipt Note with the tracking number appear"); CGST Act s.34(1), a credit note
//! for goods supplied that are returned by the recipient. Every quantity is `derived` by hand next
//! to it. All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, ApiError, Command, CommandResult, SaveVerdict};
use ledgerly_core::{Date, Decimal, Gstin, LedgerId, Outcome, Paise, Qty, Rate, UserId, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, GodownAllocation, InventoryLine, LineRefs, Voucher, VoucherMode,
};
use ledgerly_store::Actor;
use s23_fixture::{
    COMPANY, ITEM, KA_BUYER, MAIN, PURCHASE, SALES, SUPPLIER, UNIT, company_file, gstin_of,
    invoice, ok,
};
use time::macros::date;

fn line(qty: i64, ledger: Option<LedgerId>, tracking: Option<&str>) -> InventoryLine {
    InventoryLine {
        refs: LineRefs {
            tracking: tracking.map(str::to_owned),
            ..LineRefs::default()
        },
        item: ITEM,
        qty: Qty(Decimal::from(qty)),
        unit: UNIT,
        rate: Rate(Decimal::from(100)),
        discount_percent: None,
        amount: Paise::new(qty * 10_000),
        ledger,
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty: Qty(Decimal::from(qty)),
            amount: Paise::new(qty * 10_000),
        }],
    }
}

/// A note or rejection `id` of `qty` Widgets under `tracking`.
fn note(id: u64, base: BaseVoucherKind, on: Date, qty: i64, tracking: Option<&str>) -> Voucher {
    let sales = matches!(
        base,
        BaseVoucherKind::DeliveryNote | BaseVoucherKind::RejectionIn
    );
    let party = if sales { KA_BUYER } else { SUPPLIER };
    let mut v = invoice(base, VoucherMode::ItemInvoice, party, None, Vec::new());
    v.id = VoucherId(id);
    v.number = Some(format!("N/{id}").into());
    v.date = on;
    v.inventory_lines = vec![line(qty, None, tracking)].into();
    v
}

/// An item invoice or a credit or debit note `id` of `qty` Widgets with its tax worked out.
fn bill(
    api: &mut Api,
    id: u64,
    base: BaseVoucherKind,
    qty: i64,
    reference: Option<&str>,
) -> Result<Outcome<CommandResult>, ApiError> {
    let sales = matches!(base, BaseVoucherKind::Sales | BaseVoucherKind::CreditNote);
    let (party, ledger) = if sales {
        (KA_BUYER, SALES)
    } else {
        (SUPPLIER, PURCHASE)
    };
    let mut v = invoice(base, VoucherMode::ItemInvoice, party, Some(29), Vec::new());
    v.id = VoucherId(id);
    v.inventory_lines = vec![line(qty, Some(ledger), None)].into();
    v.reference = reference.map(Into::into);
    let built = ok(api.invoice_gst(&v));
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    v.number = Some(format!("V/{id}").into());
    api.execute(Command::PostVoucher(v))
}

fn refusal(out: Result<Outcome<CommandResult>, ApiError>) -> String {
    match out {
        Err(e) => e.to_string(),
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    }
}

fn post(api: &mut Api, v: Voucher) -> Result<Outcome<CommandResult>, ApiError> {
    api.execute(Command::PostVoucher(v))
}

const DAY_1: Date = date!(2026 - 06 - 01);
const DAY_2: Date = date!(2026 - 06 - 02);
const DAY_3: Date = date!(2026 - 06 - 03);

#[test]
fn a_customer_cannot_return_more_than_the_delivery_notes_sent() {
    use BaseVoucherKind::{DeliveryNote, RejectionIn};
    let (_dir, mut api) = company_file();
    ok(post(&mut api, note(1, DeliveryNote, DAY_1, 30, Some("D2"))));
    ok(post(&mut api, note(2, RejectionIn, DAY_2, 5, Some("D2"))));
    // derived: 5 + 60 = 65 returned of the 30 delivered.
    let sixty = note(3, RejectionIn, DAY_3, 60, Some("D2"));
    let SaveVerdict::Refused(why) = api.save_check(&sixty).unwrap().verdict else {
        panic!("expected a refusal")
    };
    let said = refusal(post(&mut api, sixty));
    assert_eq!(why, said);
    for part in ["65 pcs of Widget", "D2", "30 pcs", "Ka Buyer"] {
        assert!(said.contains(part), "{part} is not in: {said}");
    }
    // derived: 5 + 25 = 30, all of it.
    ok(post(&mut api, note(3, RejectionIn, DAY_3, 25, Some("D2"))));
    refusal(post(&mut api, note(4, RejectionIn, DAY_3, 1, Some("D2"))));
}

#[test]
fn a_number_never_used_and_a_date_before_the_note_have_nothing_to_return() {
    use BaseVoucherKind::{DeliveryNote, RejectionIn};
    let (_dir, mut api) = company_file();
    ok(post(&mut api, note(1, DeliveryNote, DAY_2, 30, Some("D2"))));
    let said = refusal(post(&mut api, note(2, RejectionIn, DAY_3, 1, Some("D9"))));
    assert!(
        said.contains("No delivery note of Ka Buyer") && said.contains("D9"),
        "{said}"
    );
    // The goods left on 2 June, so none of them can be back on 1 June.
    refusal(post(&mut api, note(2, RejectionIn, DAY_1, 1, Some("D2"))));
    // Not Applicable names no note to compare with (purchases FAQ: "with or without selecting the
    // tracking number").
    ok(post(&mut api, note(2, RejectionIn, DAY_3, 1, None)));
}

#[test]
fn a_supplier_cannot_be_sent_back_more_than_the_receipt_notes_brought() {
    use BaseVoucherKind::{ReceiptNote, RejectionOut};
    let (_dir, mut api) = company_file();
    ok(post(&mut api, note(1, ReceiptNote, DAY_1, 100, None)));
    ok(post(&mut api, note(2, ReceiptNote, DAY_1, 20, Some("R1"))));
    // derived: 21 of the 20 received under R1, though 120 are held.
    let said = refusal(post(&mut api, note(3, RejectionOut, DAY_2, 21, Some("R1"))));
    assert!(
        said.contains("21 pcs") && said.contains("20 pcs were received from Supplier"),
        "{said}"
    );
    ok(post(&mut api, note(3, RejectionOut, DAY_2, 20, Some("R1"))));
}

#[test]
fn the_note_cannot_be_lowered_or_cancelled_under_its_returns() {
    use BaseVoucherKind::{DeliveryNote, RejectionIn};
    let (_dir, mut api) = company_file();
    ok(post(&mut api, note(1, DeliveryNote, DAY_1, 30, Some("D2"))));
    ok(post(&mut api, note(2, RejectionIn, DAY_2, 25, Some("D2"))));
    // derived: 25 returned of 20.
    let lowered = note(1, DeliveryNote, DAY_1, 20, Some("D2"));
    refusal(api.execute(Command::AlterVoucher(lowered)));
    refusal(api.execute(Command::CancelVoucher(VoucherId(1))));
    // derived: 25 of 25.
    let lowered = note(1, DeliveryNote, DAY_1, 25, Some("D2"));
    ok(api.execute(Command::AlterVoucher(lowered)));
}

#[test]
fn credit_and_debit_notes_return_no_more_than_their_invoice() {
    use BaseVoucherKind::{CreditNote, DebitNote, Purchase, Sales};
    let (_dir, mut api) = company_file();
    ok(bill(&mut api, 1, Purchase, 50, Some("NST/7")));
    ok(bill(&mut api, 2, Sales, 10, None));
    ok(bill(&mut api, 3, CreditNote, 7, Some("V/2")));
    // derived: 7 + 4 = 11 of the 10 sold on V/2.
    let said = refusal(bill(&mut api, 4, CreditNote, 4, Some("v/2")));
    assert!(
        said.contains("11 pcs of Widget") && said.contains("invoice V/2"),
        "{said}"
    );
    ok(bill(&mut api, 4, CreditNote, 3, Some("V/2")));
    // derived: 51 of the 50 on the supplier's bill NST/7.
    let said = refusal(bill(&mut api, 5, DebitNote, 51, Some("NST/7")));
    assert!(
        said.contains("51 pcs") && said.contains("bill NST/7 of Supplier"),
        "{said}"
    );
    // A reference that is no invoice in the books names nothing to compare with.
    ok(bill(&mut api, 5, CreditNote, 4, Some("OLD/1")));
}

#[test]
fn an_import_brings_an_excess_in() {
    use BaseVoucherKind::{DeliveryNote, RejectionIn};
    let (_dir, mut api) = company_file();
    ok(post(&mut api, note(1, DeliveryNote, DAY_1, 30, Some("D2"))));
    api.set_actor(Actor::Import {
        job: "old books".to_owned(),
        on_behalf_of: UserId(1),
    });
    ok(post(&mut api, note(2, RejectionIn, DAY_2, 60, Some("D2"))));
    api.set_actor(Actor::User(UserId(1)));
    // derived: 60 of 30 is there already; lowering it to 40 makes it no worse.
    let lower = note(2, RejectionIn, DAY_2, 40, Some("D2"));
    ok(api.execute(Command::AlterVoucher(lower)));
}

// derived: each GSTIN of the company numbers its own invoices (CGST Rule 46(b), CGST Act s.25(4)),
// so Karnataka and Maharashtra each sell 10 Widgets to one buyer on an invoice S/1. Karnataka's
// credit note against S/1 can take back Karnataka's 10, not the 20 of both.
#[test]
fn a_note_of_one_gstin_is_not_set_against_the_sale_of_another() {
    use BaseVoucherKind::{CreditNote, Sales};
    let (_dir, mut api) = company_file();
    let (ka, mh) = (gstin_of(COMPANY), gstin_of("27ABCDE1234F1Z"));
    ok(api.add_gst_registration(&mh, date!(2026 - 04 - 01), false));
    let mut bill = |id: u64, base, own: &Gstin, qty, number: &str, reference: Option<&str>| {
        let mut v = invoice(
            base,
            VoucherMode::ItemInvoice,
            KA_BUYER,
            Some(29),
            Vec::new(),
        );
        v.id = VoucherId(id);
        v.rare.gst_registration = Some(own.clone());
        v.inventory_lines = vec![line(qty, Some(SALES), None)].into();
        v.reference = reference.map(Into::into);
        let built = ok(api.invoice_gst(&v));
        v.ledger_lines = built.ledger_lines.into();
        v.gst = Some(Box::new(built.stored));
        v.number = Some(number.to_owned().into());
        api.execute(Command::PostVoucher(v))
    };
    ok(bill(1, Sales, &ka, 10, "S/1", None));
    ok(bill(2, Sales, &mh, 10, "S/1", None));
    let said = refusal(bill(3, CreditNote, &ka, 12, "C/1", Some("S/1")));
    for part in ["12 pcs of Widget", "S/1", "10 pcs"] {
        assert!(said.contains(part), "{part} is not in: {said}");
    }
    ok(bill(3, CreditNote, &ka, 10, "C/1", Some("S/1")));
    ok(bill(4, CreditNote, &mh, 10, "C/1", Some("S/1")));
}
