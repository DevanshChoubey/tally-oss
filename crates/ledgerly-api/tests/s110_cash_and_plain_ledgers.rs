//! Round s110: a cash sale with Cash as the party in GSTR-1 and GSTR-3B, and the input credit of a
//! purchase whose Purchases ledger has no GST details of its own.
//!
//! Provenance: `derived`.
//! * CGST Rules, rule 46(d) and (f) (<https://cbic-gst.gov.in/pdf/CGST-Rules-2017-Part-A-Rules.pdf>,
//!   read 2026-12-21): the invoice carries the recipient's GSTIN "if registered", and an
//!   unregistered recipient's name below fifty thousand rupees only on request. A cash sale names no
//!   registered recipient, so it is in Table 7, "Taxable supplies ... to unregistered persons" (GST
//!   Council flyer, chapter 33).
//! * CGST Act s.16(1) (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read
//!   2026-12-21): credit of "input tax charged on any supply of goods or services or both". The
//!   supply decides, not the ledger it is booked to.
//!
//! The figures by hand: the Widget at 18 per cent. A sale of 10,000.00 carries CGST and SGST of
//! 900.00 each in Karnataka and IGST of 1,800.00 to Maharashtra. A purchase of 5,000.00 from the
//! Karnataka supplier carries CGST and SGST of 450.00 each.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Bucket, Command, InterStateRecipient};
use ledgerly_core::{FinancialYear, LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId};
use ledgerly_gst_formats::gstr1::{ItemTax, RecipientId};
use ledgerly_model::{BaseVoucherKind, LedgerLine, LineRare, ReservedGroup, Voucher, VoucherMode};
use s23_fixture::{
    BUYER_GSTIN, COMPANY, MH_BUYER, PURCHASE, SUPPLIER, company_file, gstin_of, invoice, items,
    note_of, ok, plain, save_note, state,
};
use time::macros::date;

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

/// A Cash ledger, as the setup screen makes for every company; the fixture's file has none.
fn cash(api: &mut Api) -> LedgerId {
    let new = plain(LedgerId(0), "Cash", ReservedGroup::CashInHand);
    ok(api.execute(Command::CreateLedger(new)));
    let books = ok(api.books());
    let found = books.masters.ledgers.values().find(|l| l.name == "Cash");
    found.unwrap().id
}

fn sell(api: &mut Api, party: LedgerId, pos: u8) {
    let sale = note_of(BaseVoucherKind::Sales, party, Some(pos), 10, 1_000_000);
    let _ = save_note(api, "INV/0001", sale);
}

#[test]
fn a_cash_sale_in_the_state_is_in_table_7() {
    let (_dir, mut api) = company_file();
    let cash = cash(&mut api);
    sell(&mut api, cash, 29);
    let gstin = gstin_of(COMPANY);
    let ret = ok(api.gstr1(&gstin, october()));
    assert!(ret.is_complete(), "{:?}", ret.buckets);
    assert_eq!(ret.gstr1.b2cs.len(), 1);
    let row = &ret.gstr1.b2cs[0];
    assert!(row.intra_state);
    assert_eq!(row.pos, state(29));
    assert_eq!(row.line.taxable, Paise::new(1_000_000));
    assert_eq!(
        row.line.tax,
        ItemTax::CgstSgst {
            cgst: Paise::new(90_000),
            sgst: Paise::new(90_000)
        }
    );
    let _ = ok(api.gstr1_json(&gstin, october()));
}

// A cash sale with a place of supply in Maharashtra: Table 7 (11,800.00 is under the Rs 1,00,000
// limit of Table 5), and GSTR-3B 3.2 takes it as a supply to an unregistered person.
#[test]
fn a_cash_sale_to_another_state_is_in_table_3_2_too() {
    let (_dir, mut api) = company_file();
    let cash = cash(&mut api);
    sell(&mut api, cash, 27);
    let gstin = gstin_of(COMPANY);
    let ret = ok(api.gstr1(&gstin, october()));
    let row = &ret.gstr1.b2cs[0];
    assert!(!row.intra_state);
    assert_eq!(row.line.tax, ItemTax::Igst(Paise::new(180_000)));
    let three_b = ok(api.gstr3b(&gstin, october()));
    let Outcome::Value(rows) = &three_b.inter_state_supplies else {
        panic!("3.2 was not worked out: {:?}", three_b.inter_state_supplies);
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].recipient, InterStateRecipient::Unregistered);
    assert_eq!(rows[0].place_of_supply, state(27));
    assert_eq!(rows[0].taxable_value, Paise::new(1_000_000));
    assert_eq!(rows[0].igst, Paise::new(180_000));
}

// A customer whose registration nobody has said may be registered, in an SEZ or abroad: still held.
// Both returns name the voucher or the party, and the field to set.
#[test]
fn a_customer_without_details_is_still_held_back() {
    let (_dir, mut api) = company_file();
    let walk_in = LedgerId(40);
    ok(api.execute(Command::CreateLedger(plain(
        walk_in,
        "Walk-in",
        ReservedGroup::SundryDebtors,
    ))));
    sell(&mut api, walk_in, 29);
    let gstin = gstin_of(COMPANY);
    let ret = ok(api.gstr1(&gstin, october()));
    assert_eq!(ret.buckets[0].bucket, Bucket::NeedsCorrection);
    let reason = ret.buckets[0].reason.as_deref().unwrap();
    assert!(reason.contains("`Walk-in`"), "{reason}");
    assert!(reason.contains("set Registration"), "{reason}");
    match api.gstr3b(&gstin, october()).unwrap() {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("INV/0001"), "{}", u.reason);
            assert!(u.reason.contains("`Walk-in`"), "{}", u.reason);
            assert!(u.reason.contains("set Registration"), "{}", u.reason);
        }
        Outcome::Value(w) => panic!("the sale was placed by a guess: {w:?}"),
    }
    assert_eq!(
        ret.gstr1.b2cs,
        [] as [ledgerly_gst_formats::gstr1::B2csRow; 0]
    );
}

// The Purchases ledger of the shared company has no GST details; the Widget has them (HSN 8501,
// under no heading of s.17(5)), so the credit is worked out: 4(A)(5) CGST and SGST 450.00 each.
#[test]
fn a_plain_purchases_ledger_takes_the_items_gst_details() {
    let (_dir, mut api) = company_file();
    let bought = Voucher {
        id: VoucherId(1),
        reference: Some("B-1".into()),
        reference_date: Some(date!(2026 - 10 - 05)),
        inventory_lines: items(10, 500_000, PURCHASE).into(),
        ..invoice(
            BaseVoucherKind::Purchase,
            VoucherMode::ItemInvoice,
            SUPPLIER,
            Some(29),
            Vec::new(),
        )
    };
    let _ = save_note(&mut api, "PB/0001", bought);
    let w = ok(api.gstr3b(&gstin_of(COMPANY), october()));
    assert_eq!(w.itc_all_other.central, Paise::new(45_000));
    assert_eq!(w.itc_all_other.state_ut, Paise::new(45_000));
    assert_eq!(w.itc_all_other.integrated, Paise::ZERO);
}

// The same sale to Maharashtra, whose source names the Maharashtra buyer's GSTIN (kept by the
// import, plain or as an element with its type): it is no sale to an unregistered person, so
// GSTR-1 and the GSTR-9 over it name it, and GSTR-3B gives the tax of 3.1(a), IGST 1,800.00, the
// same whoever the buyer is, but not 3.2. With the buyer's ledger as the party it is a Table 4
// invoice, and 3.2 is worked out: nil, as the buyer is registered.
#[test]
fn a_cash_sale_that_names_a_registered_buyer_waits_for_its_ledger() {
    let buyer = gstin_of(BUYER_GSTIN);
    for kept in [
        buyer.to_string(),
        format!("<PARTYGSTIN TYPE=\"String\">{buyer}</PARTYGSTIN>"),
    ] {
        let (_dir, mut api) = company_file();
        let cash = cash(&mut api);
        let mut sale = note_of(BaseVoucherKind::Sales, cash, Some(27), 10, 1_000_000);
        sale.rare.extra.insert("PARTYGSTIN".to_owned(), kept);
        let id = save_note(&mut api, "INV/0001", sale);
        let gstin = gstin_of(COMPANY);

        let ret = ok(api.gstr1(&gstin, october()));
        assert_eq!(ret.buckets[0].bucket, Bucket::NeedsCorrection);
        let reason = ret.buckets[0].reason.as_deref().unwrap();
        assert!(reason.contains(&buyer.to_string()), "{reason}");
        assert!(reason.contains("Create a ledger"), "{reason}");
        assert_eq!(
            ret.gstr1.b2cs,
            [] as [ledgerly_gst_formats::gstr1::B2csRow; 0]
        );
        let year = FinancialYear::april(2026).unwrap();
        match api.gstr9(&gstin, year, date!(2027 - 04 - 30)).unwrap() {
            Outcome::Unsupported(u) => assert!(u.reason.contains("INV/0001"), "{}", u.reason),
            Outcome::Value(w) => panic!("the year was added up without the sale: {w:?}"),
        }
        let three_b = ok(api.gstr3b(&gstin, october()));
        assert_eq!(three_b.outward_taxable_value, Paise::new(1_000_000));
        assert_eq!(three_b.outward_tax.integrated, Paise::new(180_000));
        match &three_b.inter_state_supplies {
            Outcome::Unsupported(u) => assert!(u.reason.contains("INV/0001"), "{}", u.reason),
            Outcome::Value(rows) => panic!("3.2 took a registered buyer: {rows:?}"),
        }

        let mut fixed = ok(api.books()).vouchers.get(&id).unwrap().clone();
        fixed.party = Some(MH_BUYER);
        for line in &mut fixed.ledger_lines {
            if line.ledger == cash {
                line.ledger = MH_BUYER;
            }
        }
        ok(api.execute(Command::AlterVoucher(fixed)));
        let ret = ok(api.gstr1(&gstin, october()));
        assert!(ret.is_complete(), "{:?}", ret.buckets);
        assert_eq!(ret.gstr1.b2b.len(), 1);
        assert_eq!(ret.gstr1.b2b[0].ctin, RecipientId::Gstin(buyer.clone()));
        let three_b = ok(api.gstr3b(&gstin, october()));
        assert_eq!(three_b.inter_state_supplies, Outcome::Value(Vec::new()));
    }
}

// Cash is no supplier: it has no registration to set, and the reason says what to do instead.
#[test]
fn a_purchase_with_cash_as_the_party_asks_for_the_supplier() {
    let (_dir, mut api) = company_file();
    let cash = cash(&mut api);
    let line = |ledger, amount| LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: LineRare::new(),
    };
    let bought = Voucher {
        number: Some("PB/1".into()),
        reference: Some("B-1".into()),
        reference_date: Some(date!(2026 - 10 - 05)),
        inventory_lines: items(10, 500_000, PURCHASE).into(),
        ..invoice(
            BaseVoucherKind::Purchase,
            VoucherMode::ItemInvoice,
            cash,
            Some(29),
            vec![
                line(PURCHASE, SignedAmount::dr(Paise::new(500_000))),
                line(cash, SignedAmount::cr(Paise::new(500_000))),
            ],
        )
    };
    ok(api.execute(Command::PostVoucher(bought)));
    let told = format!("{:?}", api.gstr3b(&gstin_of(COMPANY), october()).unwrap());
    assert!(told.contains("`Cash`, which is no supplier"), "{told}");
}
