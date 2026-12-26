//! Round s97: the tax on an advance received, posted through the engine, reaches GSTR-1 Tables
//! 11A and 11B and GSTR-3B 3.1(a), and the JSON export says it is not carried.
//!
//! Provenance: `derived`, by hand, written beside each case. The amount received includes the tax
//! (the accounting product's help, <https://help.tallysolutions.com/advances-received/>, read
//! 2026-12-20: "Advance Amount, which includes GST"); the tax of a head is the amount times its
//! percent over 100 plus the rate; Tables 11A and 11B are as the GSTR-1 user guide describes them
//! (<https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm>,
//! read 2026-12-20) and 3.1(a) is filled from them (GSTR-3B user guide, read 2026-12-20).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{ADVANCE_KEY, Api, Command, PartyBill};
use ledgerly_core::{DrCr, LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId};
use ledgerly_gst::gstr1::Bucket;
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, LedgerLine, ReservedGroup,
    Voucher, VoucherMode,
};
use s23_fixture::{COMPANY, SALES, gstin_of, invoice, items, ok, party, plain};
use time::macros::date;

const BILLED: LedgerId = LedgerId(41);
const CASH: LedgerId = LedgerId(42);

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

fn line(ledger: LedgerId, side: DrCr, paise: i64) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount: SignedAmount {
            amount: Paise::new(paise),
            side,
        },
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

/// The shared company file with a bill-wise Karnataka buyer and a cash ledger.
fn file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = s23_fixture::company_file();
    let mut billed = party(
        BILLED,
        "Billed Buyer",
        ReservedGroup::SundryDebtors,
        "29FGHIJ5678K1Z",
        29,
    );
    billed.bill_wise = Some(BillWiseConfig {
        default_credit_days: Some(30),
    });
    ok(api.execute(Command::CreateLedger(billed)));
    ok(api.execute(Command::CreateLedger(plain(
        CASH,
        "Petty cash",
        ReservedGroup::CashInHand,
    ))));
    (dir, api)
}

/// Posts voucher `id`: a receipt of `paise` on 10 Oct 2026 that opens the advance `ADV-1`, with
/// the GST details `details`.
fn post_advance(api: &mut Api, id: u64, paise: i64, details: &str) {
    let mut credit = line(BILLED, DrCr::Cr, paise);
    credit.bills = vec![BillAllocation {
        kind: BillRefKind::Advance,
        name: "ADV-1".to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::cr(Paise::new(paise)),
    }]
    .into();
    let mut receipt: Voucher = invoice(
        BaseVoucherKind::Receipt,
        VoucherMode::AsVoucher,
        BILLED,
        None,
        vec![line(CASH, DrCr::Dr, paise), credit],
    );
    receipt.party = None;
    receipt.date = date!(2026 - 10 - 10);
    receipt.id = VoucherId(id);
    receipt
        .rare
        .extra
        .insert(ADVANCE_KEY.to_owned(), details.to_owned());
    let _ = ok(api.execute(Command::PostVoucher(receipt)));
}

/// Posts voucher `id`: a sale of 10 Widgets for 10,000.00 on 5 Nov 2026 to the buyer in Karnataka,
/// 18% (CGST 900.00 + SGST 900.00), that sets all 11,800.00 against `ADV-1`.
fn post_invoice(api: &mut Api, id: u64) {
    let mut v: Voucher = Voucher {
        inventory_lines: items(10, 1_000_000, SALES).into(),
        ..invoice(
            BaseVoucherKind::Sales,
            VoucherMode::ItemInvoice,
            BILLED,
            Some(29),
            Vec::new(),
        )
    };
    v.id = VoucherId(id);
    v.date = date!(2026 - 11 - 05);
    let refs = [PartyBill {
        kind: BillRefKind::Against,
        name: "ADV-1".to_owned(),
        amount: Some(Paise::new(1_180_000)),
        credit_days: None,
        due_date: None,
        forex: None,
    }];
    let built = ok(api.invoice_gst_with_bills(&v, &refs));
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    let _ = ok(api.execute(Command::PostVoucher(v)));
}

#[test]
fn a_posted_advance_is_in_11a_then_taken_off_in_11b_and_the_return_carries_it() {
    // derived: an advance of 11,800.00 for services at 18%, place of supply Karnataka (29, the
    // company's State): CGST = SGST = 1,180,000 x 9 / 118 = 90,000 paise, taxable 1,000,000.
    // October: Table 11A has that one row; the receipt is `NotRelevant` (its tax is in the
    // table); GSTR-3B 3.1(a) = taxable 1,000,000 and 90,000 + 90,000 (no invoice yet).
    // November: a sale of 10,000.00 sets all of it against the advance; the sale's own tax is
    // 90,000 + 90,000 and 11B takes the advance's 1,000,000 and 90,000 + 90,000 off, so 3.1(a)
    // is nil: the tax is counted once, in October.
    let (_dir, mut api) = file();
    post_advance(&mut api, 2, 1_180_000, "services;18;29");
    let gstin = gstin_of(COMPANY);
    let oct = ok(api.gstr1(&gstin, october()));
    assert_eq!(oct.advances.received.len(), 1);
    let row = &oct.advances.received[0];
    assert_eq!(row.gross, Paise::new(1_180_000));
    assert_eq!(row.taxable, Paise::new(1_000_000));
    assert_eq!(row.tax.central, Paise::new(90_000));
    assert_eq!(row.tax.state_ut, Paise::new(90_000));
    assert_eq!(row.tax.integrated, Paise::ZERO);
    let bucket = oct
        .buckets
        .iter()
        .find(|b| b.voucher == VoucherId(2))
        .unwrap();
    assert_eq!(bucket.bucket, Bucket::NotRelevant);
    assert!(oct.is_complete());
    let sections = oct.sections().unwrap();
    let a = sections.iter().find(|s| s.code == "11A").unwrap();
    assert_eq!(a.taxable, Some(Paise::new(1_000_000)));
    assert_eq!(a.tax, Some(Paise::new(180_000)));
    assert!(sections.iter().all(|s| s.code != "11B"));
    let w = ok(api.gstr3b(&gstin, october()));
    assert_eq!(w.outward_taxable_value, Paise::new(1_000_000));
    assert_eq!(w.outward_tax.central, Paise::new(90_000));
    assert_eq!(w.outward_tax.state_ut, Paise::new(90_000));

    post_invoice(&mut api, 3);
    let nov = ok(api.gstr1(&gstin, november()));
    assert_eq!(nov.advances.received, vec![]);
    assert_eq!(nov.advances.adjusted.len(), 1);
    assert_eq!(nov.advances.adjusted[0].taxable, Paise::new(1_000_000));
    assert_eq!(nov.advances.adjusted[0].tax.central, Paise::new(90_000));
    let b = nov.sections().unwrap();
    assert_eq!(
        b.iter().find(|s| s.code == "11B").unwrap().tax,
        Some(Paise::new(180_000))
    );
    let w = ok(api.gstr3b(&gstin, november()));
    assert_eq!(w.outward_taxable_value, Paise::ZERO);
    assert_eq!(w.outward_tax.central, Paise::ZERO);
    assert_eq!(w.outward_tax.state_ut, Paise::ZERO);
    // GSTR-1's taxable value (tables 4A, 5, 7 and 11A less 11B) agrees with 3.1(a): 1,000,000 of
    // the sale less 1,000,000 of 11B is 0 on both sides.
    let agreement = match nov.taxable_vs_gstr3b(&w).unwrap() {
        Outcome::Value(a) => a,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert!(agreement.agrees(), "{agreement:?}");
}

#[test]
fn the_json_export_refuses_a_period_with_advances_and_says_why() {
    // derived: the JSON writer has no layout for Tables 11A and 11B (no page read gives their
    // keys), so a file for a period that has them would be short: refused, the tables remain on
    // the screen.
    let (_dir, mut api) = file();
    post_advance(&mut api, 2, 1_180_000, "services;18;29");
    let out = api.gstr1_json(&gstin_of(COMPANY), october()).unwrap();
    match out {
        Outcome::Unsupported(u) => assert!(u.reason.contains("11A"), "{}", u.reason),
        Outcome::Value(json) => panic!("expected Unsupported, got {json}"),
    }
}

#[test]
fn an_advance_with_no_details_is_named_and_the_return_is_incomplete() {
    // derived: the receipt kept no GST details, so its tax is unknown: the receipt needs
    // correction, GSTR-1 is incomplete and GSTR-3B is refused naming the receipt.
    let (_dir, mut api) = file();
    post_advance(&mut api, 2, 1_180_000, "");
    let stored = ok(api.gstr1(&gstin_of(COMPANY), october()));
    assert!(!stored.is_complete());
    let bucket = stored
        .buckets
        .iter()
        .find(|b| b.voucher == VoucherId(2))
        .unwrap();
    assert_eq!(bucket.bucket, Bucket::NeedsCorrection);
    match api.gstr3b(&gstin_of(COMPANY), october()).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("receipt"), "{}", u.reason),
        Outcome::Value(w) => panic!("expected Unsupported, got {w:?}"),
    }
}

#[test]
fn an_invoice_in_another_state_than_the_advance_makes_3_1_a_negative_with_its_sign() {
    // derived: the advance's place of supply is Maharashtra (27): IGST 1,180,000 x 18 / 118 =
    // 180,000, none central or state, on a value of 1,000,000. The sale in November is intra-State:
    // value 1,000,000, CGST and SGST 90,000 each, no IGST. FORM GSTR-3B, instruction 1, takes
    // "value of advances adjusted against invoices" off, so the value is 1,000,000 - 1,000,000 = 0
    // and IGST is 0 - 180,000. The month is after September 2024, from when table 3.1 takes negative
    // values (portal manual "Create and Submit GSTR-3B",
    // <https://tutorial.gst.gov.in/userguide/returns/Create_and_Submit_GSTR3B.htm>, read 2026-12-25).
    // Before that page was read for advances, this test asserted a refusal.
    let (_dir, mut api) = file();
    post_advance(&mut api, 2, 1_180_000, "services;18;27");
    post_invoice(&mut api, 3);
    let w = ok(api.gstr3b(&gstin_of(COMPANY), november()));
    assert_eq!(w.outward_taxable_value, Paise::ZERO);
    let t = w.outward_tax;
    assert_eq!(t.integrated, Paise::new(-180_000));
    assert_eq!(
        (t.central, t.state_ut),
        (Paise::new(90_000), Paise::new(90_000))
    );
    // The payment of tax of such a month stays refused by name.
    assert!(w.outward_below_zero());
}
