//! Round s106: the cases of the customer debit note (round s105) that had no test.
//!
//! Provenance: `derived`, by hand beside each case, from the sources round s105 recorded (read
//! 2026-12-20):
//! * CGST Act s.34(3) and (4): a debit note is declared in the return of the month it is issued
//!   (<https://cbic-gst.gov.in/hindi/CGST-bill-e.html>).
//! * GST Council flyer, chapter 33: Table 7 is net of debit and credit notes, so a debit note on a
//!   small sale to an unregistered buyer adds to the Table 7 row of its place and rate
//!   (<https://gstcouncil.gov.in/sites/default/files/e-version-gst-flyers/51_GST_Flyer_Chapter33.pdf>).
//! * GSTR-3B help: 3.1(a) is filled from the GSTR-1 tables including 9B
//!   (<https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm>).
//!
//! The Widget is taxed at 18 per cent. A sale of 10 Widgets for Rs 10,000.00 carries tax of
//! 10,000.00 x 18 / 100 = 1,800.00 (invoice value 11,800.00, under the Rs 1,00,000 limit of a B2CL
//! invoice). A note of 10 November 2026 that raises the taxable value by Rs 1,000.00 carries tax of
//! 1,000.00 x 18 / 100 = 180.00 and is worth 1,180.00: inter-State IGST 180.00, intra-State CGST
//! 90.00 and SGST 90.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Bucket, Command, CompositionCategory, ReconState};
use ledgerly_core::{
    Clock, Decimal, LedgerId, Outcome, Paise, Period, Qty, Rate, SignedAmount, Uin, VoucherId,
};
use ledgerly_gst_formats::gstr1::{B2csKind, DocType, ItemTax, LineItem};
use ledgerly_model::{
    Address, BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, EcommerceSection,
    EcommerceSupply, GodownAllocation, InventoryLine, Ledger, LedgerLine, PartyDetails,
    RegistrationType, ReservedGroup, Voucher, VoucherMode,
};
use s23_fixture::{
    COMPANY, KA_BUYER, MAIN, PURCHASE, SALES, SUPPLIER, UNIT, company_file, gstin_of, invoice,
    note_of, ok, party, plain, state,
};
use time::OffsetDateTime;
use time::macros::date;

const UNREG_MH: LedgerId = LedgerId(40);
const UNREG_KA: LedgerId = LedgerId(41);
const BILLED: LedgerId = LedgerId(42);
const CASH: LedgerId = LedgerId(43);
const SEZ_UNIT: LedgerId = LedgerId(44);
const UIN_HOLDER: LedgerId = LedgerId(45);
const OPERATOR: LedgerId = LedgerId(46);

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

/// An unregistered buyer (no GSTIN) in `code`.
fn unregistered(id: LedgerId, name: &str, code: u8) -> Ledger {
    Ledger {
        party: Some(PartyDetails {
            registration: RegistrationType::Unregistered,
            gstin: None,
            pan: None,
            state: Some(state(code)),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..plain(id, name, ReservedGroup::SundryDebtors)
    }
}

fn create(api: &mut Api, ledger: Ledger) {
    ok(api.execute(Command::CreateLedger(ledger)));
}

/// Posts a sale of 10 Widgets on 5 October 2026 to `party_id`, as voucher `id` numbered `number`,
/// with the place of supply and the amount in paise as `(pos, amount)`.
fn post_sale(api: &mut Api, id: u64, number: &str, party_id: LedgerId, (pos, amount): (u8, i64)) {
    let mut sale = note_of(BaseVoucherKind::Sales, party_id, Some(pos), 10, amount);
    sale.id = VoucherId(id);
    sale.number = Some(number.to_owned().into());
    let built = ok(api.invoice_gst(&sale));
    sale.ledger_lines = built.ledger_lines.into();
    sale.gst = Some(Box::new(built.stored));
    ok(api.execute(Command::PostVoucher(sale)));
}

/// A price-rise line: no quantity and no rate, an amount only.
fn rise_lines(amount: i64) -> Vec<InventoryLine> {
    vec![InventoryLine {
        refs: ledgerly_model::LineRefs::default(),
        item: s23_fixture::ITEM,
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

/// A debit note raised on `party_id`'s invoice `INV/0001` of 5 October, dated 10 November 2026,
/// that raises the taxable value by `amount` paise, as voucher 2.
fn customer_note(party_id: LedgerId, pos: u8, amount: i64) -> Voucher {
    let base = invoice(
        BaseVoucherKind::DebitNote,
        VoucherMode::ItemInvoice,
        party_id,
        Some(pos),
        Vec::new(),
    );
    let mut note = Voucher {
        id: VoucherId(2),
        date: date!(2026 - 11 - 10),
        reference: Some("INV/0001".into()),
        reference_date: Some(date!(2026 - 10 - 05)),
        inventory_lines: rise_lines(amount).into(),
        ..base
    };
    note.rare.customer_debit_note = true;
    note
}

/// Posts `draft` with its engine-built tax as the screen does, and gives the stored voucher.
fn post(api: &mut Api, number: &str, draft: Voucher) -> Voucher {
    let built = ok(api.invoice_gst(&draft));
    let mut stored = draft;
    stored.ledger_lines = built.ledger_lines.into();
    stored.gst = Some(Box::new(built.stored));
    stored.number = Some(number.to_owned().into());
    ok(api.execute(Command::PostVoucher(stored)))
        .posted
        .unwrap()
}

fn rate_row(taxable: i64, tax: ItemTax) -> LineItem {
    LineItem {
        rate: Rate(Decimal::from(18)),
        taxable: Paise::new(taxable),
        tax,
        cess: Paise::ZERO,
    }
}

fn halves(each: i64) -> ItemTax {
    ItemTax::CgstSgst {
        cgst: Paise::new(each),
        sgst: Paise::new(each),
    }
}

// derived: inter-State, an unregistered buyer in Maharashtra. The October sale is 10,000.00 + IGST
// 1,800.00 = 11,800.00, a B2CS supply: Table 7 of October holds taxable 10,000.00 with IGST
// 1,800.00. The note of 10 November adds taxable 1,000.00 with IGST 180.00 to the Table 7 row of
// place 27 at 18 per cent in November's return (and not in October's); no Table 9B note is written
// for a B2CS invoice. GSTR-3B of November, 3.1(a), has taxable 1,000.00 and IGST 180.00 from the
// note alone.
#[test]
fn a_small_inter_state_note_adds_to_its_table_7_row() {
    let (_dir, mut api) = company_file();
    create(&mut api, unregistered(UNREG_MH, "Walk-in MH", 27));
    post_sale(&mut api, 1, "INV/0001", UNREG_MH, (27, 1_000_000));
    let _ = post(&mut api, "DN/0001", customer_note(UNREG_MH, 27, 100_000));
    let gstin = gstin_of(COMPANY);
    let nov = ok(api.gstr1(&gstin, november()));
    assert_eq!(nov.gstr1.b2cs.len(), 1);
    let row = &nov.gstr1.b2cs[0];
    assert!(!row.intra_state);
    assert!(matches!(row.kind, B2csKind::Other));
    assert_eq!(row.pos, state(27));
    assert_eq!(
        row.line,
        rate_row(100_000, ItemTax::Igst(Paise::new(18_000)))
    );
    assert!(nov.gstr1.cdnr.is_empty() && nov.gstr1.cdnur.is_empty());
    let oct = ok(api.gstr1(&gstin, october()));
    assert_eq!(oct.gstr1.b2cs.len(), 1);
    assert_eq!(
        oct.gstr1.b2cs[0].line,
        rate_row(1_000_000, ItemTax::Igst(Paise::new(180_000)))
    );
    let three_b = ok(api.gstr3b(&gstin, november()));
    assert_eq!(three_b.outward_taxable_value, Paise::new(100_000));
    assert_eq!(three_b.outward_tax.integrated, Paise::new(18_000));
    assert_eq!(three_b.outward_tax.central, Paise::ZERO);
    assert_eq!(three_b.outward_vouchers, vec![VoucherId(2)]);
}

// derived: intra-State, an unregistered buyer in Karnataka. The October sale is 5,000.00 with
// CGST and SGST 450.00 each. A second sale of 3 November, 5,000.00 with 450.00 each, is in
// November's Table 7 row of place 29 at 18 per cent; the note of 10 November adds 1,000.00 with
// 90.00 each to that row: taxable 5,000.00 + 1,000.00 = 6,000.00, CGST and SGST 450.00 + 90.00 =
// 540.00 each. GSTR-3B 3.1(a) of November agrees: 6,000.00 and 540.00 each, from vouchers 2 and 3.
#[test]
fn an_intra_state_note_adds_to_the_row_of_its_place_and_rate() {
    let (_dir, mut api) = company_file();
    create(&mut api, unregistered(UNREG_KA, "Walk-in KA", 29));
    post_sale(&mut api, 1, "INV/0001", UNREG_KA, (29, 500_000));
    let mut second = note_of(BaseVoucherKind::Sales, UNREG_KA, Some(29), 10, 500_000);
    second.id = VoucherId(3);
    second.date = date!(2026 - 11 - 03);
    let _ = post(&mut api, "INV/0002", second);
    let _ = post(&mut api, "DN/0001", customer_note(UNREG_KA, 29, 100_000));
    let gstin = gstin_of(COMPANY);
    let nov = ok(api.gstr1(&gstin, november()));
    assert_eq!(nov.gstr1.b2cs.len(), 1);
    let row = &nov.gstr1.b2cs[0];
    assert!(row.intra_state);
    assert_eq!(row.pos, state(29));
    assert_eq!(row.line, rate_row(600_000, halves(54_000)));
    let oct = ok(api.gstr1(&gstin, october()));
    assert_eq!(oct.gstr1.b2cs[0].line, rate_row(500_000, halves(45_000)));
    let three_b = ok(api.gstr3b(&gstin, november()));
    assert_eq!(three_b.outward_taxable_value, Paise::new(600_000));
    assert_eq!(three_b.outward_tax.central, Paise::new(54_000));
    assert_eq!(three_b.outward_tax.state_ut, Paise::new(54_000));
    assert_eq!(three_b.outward_tax.integrated, Paise::ZERO);
    assert_eq!(three_b.outward_vouchers, vec![VoucherId(2), VoucherId(3)]);
}

/// The reason GSTR-1 of November gives for holding voucher 2 back.
fn held_back(api: &Api) -> String {
    let nov = ok(api.gstr1(&gstin_of(COMPANY), november()));
    let entry = nov
        .buckets
        .iter()
        .find(|b| b.voucher == VoucherId(2))
        .unwrap();
    assert_eq!(entry.bucket, Bucket::NeedsCorrection);
    assert!(!entry.in_tables);
    entry.reason.clone().unwrap_or_default()
}

/// The reason GSTR-3B of November gives for showing no figure.
fn refusal_3b(api: &Api) -> String {
    match api.gstr3b(&gstin_of(COMPANY), november()).unwrap() {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(_) => panic!("expected a refusal in GSTR-3B"),
    }
}

/// Both returns hold the note back and name it; `first` and `second` are words each must give.
fn assert_refused_in_both(api: &Api, first: &str, second: &str) {
    let reason = held_back(api);
    assert!(reason.contains("debit note DN/0001"), "{reason}");
    assert!(reason.contains(first), "{reason}");
    let why = refusal_3b(api);
    assert!(why.contains("DN/0001"), "{why}");
    assert!(why.contains(second), "{why}");
}

// derived: a supply to an SEZ unit is zero-rated. Round s111 places a debit note on one with its
// invoice (`s111_zero_rated_debit_note.rs`); this unit has no invoice INV/0001 in the books, so
// GSTR-1 still holds the note back naming it, and GSTR-3B of its month shows no figure because
// GSTR-1 does not place it.
#[test]
fn a_note_to_an_sez_unit_with_no_invoice_is_refused_naming_the_note() {
    let (_dir, mut api) = company_file();
    let mut unit = party(
        SEZ_UNIT,
        "Sez Unit",
        ReservedGroup::SundryDebtors,
        "27ZZZAB1234C1Z",
        27,
    );
    unit.party.as_mut().unwrap().registration = RegistrationType::Sez;
    create(&mut api, unit);
    // A supply to an SEZ states the IGST Act s.16(3) choice; this one pays IGST.
    let mut note = customer_note(SEZ_UNIT, 27, 100_000);
    note.rare
        .extra
        .insert("gst_supply_option".to_owned(), "with_payment".to_owned());
    let _ = post(&mut api, "DN/0001", note);
    assert_refused_in_both(&api, "names no sales invoice", "does not place it");
}

// derived: the portal's page "Credit / Debit Notes (Registered) - Add Note" takes a UIN in its field
// "Receiver GSTIN/UIN" for a debit or a credit note (GSTR-1 manual, sections 6.3, 6.7 and 6.8, read
// 2026-12-25). So the note on the October sale (Table 4A under the UIN) is a debit note of Table 9B:
// 1,000.00 inter-State at 18 per cent, IGST 180.00, value 1,180.00, and GSTR-3B 3.1(a) has the same.
// (Before that page was read for UIN holders, this test asserted a refusal.)
#[test]
fn a_note_to_a_uin_holder_is_a_9b_note_under_its_uin() {
    let (_dir, mut api) = company_file();
    let mut holder = plain(UIN_HOLDER, "Embassy", ReservedGroup::SundryDebtors);
    holder.party = Some(PartyDetails {
        registration: RegistrationType::Uin,
        gstin: None,
        pan: None,
        state: Some(state(27)),
        address: Address::default(),
        price_level: None,
        uin: Some(Uin::parse("2724XYZ00123UN2").unwrap()),
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    create(&mut api, holder);
    post_sale(&mut api, 1, "INV/0001", UIN_HOLDER, (27, 1_000_000));
    let _ = post(&mut api, "DN/0001", customer_note(UIN_HOLDER, 27, 100_000));
    let gstin = gstin_of(COMPANY);
    let nov = ok(api.gstr1(&gstin, november()));
    assert_eq!(nov.gstr1.cdnr.len(), 1, "{:?}", nov.buckets);
    assert_eq!(nov.gstr1.cdnr[0].ctin.as_str(), "2724XYZ00123UN2");
    let note = &nov.gstr1.cdnr[0].notes[0];
    assert_eq!(note.value, Paise::new(118_000));
    assert_eq!(
        note.items,
        vec![rate_row(100_000, ItemTax::Igst(Paise::new(18_000)))]
    );
    let three_b = ok(api.gstr3b(&gstin, november()));
    assert_eq!(three_b.outward_taxable_value, Paise::new(100_000));
    assert_eq!(three_b.outward_tax.integrated, Paise::new(18_000));
}

// derived: a sale through an e-commerce operator (section 52: the operator collects tax at source
// and the seller pays the GST) keeps its place in the tables, but no source read says how a debit
// note on it is placed, so both returns hold the note back and name it.
#[test]
fn a_note_on_a_sale_through_an_operator_is_refused_naming_the_note() {
    let (_dir, mut api) = company_file();
    let mut operator = party(
        OPERATOR,
        "Marketplace",
        ReservedGroup::SundryDebtors,
        "29QRSTU4321V1Z",
        29,
    );
    operator.party.as_mut().unwrap().ecommerce_operator = Some(gstin_of("29QRSTU4321V1Z"));
    create(&mut api, operator);
    let mut sale = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000);
    sale.rare.ecommerce = Some(EcommerceSupply {
        operator: OPERATOR,
        section: EcommerceSection::Collects52,
    });
    sale.number = Some("INV/0001".into());
    let built = ok(api.invoice_gst(&sale));
    sale.ledger_lines = built.ledger_lines.into();
    sale.gst = Some(Box::new(built.stored));
    ok(api.execute(Command::PostVoucher(sale)));
    let _ = post(&mut api, "DN/0001", customer_note(KA_BUYER, 29, 100_000));
    assert_refused_in_both(&api, "e-commerce operator", "e-commerce operator");
}

// derived: a note marked reverse charge is not worked out (the tax is the recipient's), so GSTR-3B
// of its month shows no figure naming the voucher, and GSTR-1 holds the voucher back and out of
// its tables. The note is entered as plain lines: the tax engine does not compute reverse charge.
#[test]
fn a_reverse_charge_note_is_refused_naming_the_note() {
    let (_dir, mut api) = company_file();
    let mut note = invoice(
        BaseVoucherKind::DebitNote,
        VoucherMode::AsVoucher,
        KA_BUYER,
        Some(29),
        vec![
            line(KA_BUYER, SignedAmount::dr(Paise::new(100_000))),
            line(SALES, SignedAmount::cr(Paise::new(100_000))),
        ],
    );
    note.id = VoucherId(2);
    note.date = date!(2026 - 11 - 10);
    note.number = Some("DN/0001".into());
    note.reference = Some("INV/0001".into());
    note.reverse_charge = true;
    note.rare.customer_debit_note = true;
    ok(api.execute(Command::PostVoucher(note)));
    let _ = held_back(&api);
    let why = refusal_3b(&api);
    assert!(why.contains("DN/0001"), "{why}");
    assert!(why.contains("reverse charge"), "{why}");
}

// derived: a composition taxpayer's CMP-08 row 1 is the outward supplies of the quarter; no source
// read says how a debit note on a customer adds to it, so a quarter holding one has no row 1 and
// the refusal names the voucher (DN/0001, dated 10 August 2026, in the quarter from 1 July).
#[test]
fn a_composition_quarter_with_a_note_has_no_row_1() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let mut firm = s23_fixture::company();
    firm.registrations[0].composition = true;
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = Api::create(&path, &firm, clock).unwrap();
    create(&mut api, unregistered(UNREG_KA, "Walk-in KA", 29));
    create(
        &mut api,
        plain(SALES, "Sales", ReservedGroup::SalesAccounts),
    );
    let mut note = invoice(
        BaseVoucherKind::DebitNote,
        VoucherMode::AsVoucher,
        UNREG_KA,
        Some(29),
        vec![
            line(UNREG_KA, SignedAmount::dr(Paise::new(100_000))),
            line(SALES, SignedAmount::cr(Paise::new(100_000))),
        ],
    );
    note.id = VoucherId(2);
    note.date = date!(2026 - 08 - 10);
    note.number = Some("DN/0001".into());
    note.rare.customer_debit_note = true;
    ok(api.execute(Command::PostVoucher(note)));
    api.set_composition_category(CompositionCategory::OtherSupplier)
        .unwrap();
    let working = ok(api.cmp08(&gstin_of(COMPANY), date!(2026 - 07 - 01)));
    match working.outward {
        Outcome::Unsupported(u) => {
            assert!(
                u.reason.contains("voucher DN/0001 dated 2026-08-10"),
                "{}",
                u.reason
            );
            assert!(
                u.reason.contains("debit note raised on a customer"),
                "{}",
                u.reason
            );
        }
        Outcome::Value(_) => panic!("expected row 1 to be refused"),
    }
}

fn open_of(api: &Api, name: &str) -> Option<(time::Date, SignedAmount)> {
    ok(api.open_bills(BILLED, date!(2026 - 12 - 01)))
        .into_iter()
        .find(|b| b.name == name)
        .map(|b| (b.date, b.open))
}

// derived: the party tracks bills. The sale of 11,800.00 opens bill INV/0001; the note of 1,180.00
// opens its own bill, named by the voucher number DN/0001, dated 10 November, open for its full
// value on the debit side. A receipt of 1,180.00 in cash against DN/0001 settles it and leaves
// INV/0001 open for 11,800.00.
#[test]
fn a_bill_wise_customer_has_the_note_open_until_a_receipt_settles_it() {
    let (_dir, mut api) = company_file();
    let billed = Ledger {
        bill_wise: Some(BillWiseConfig {
            default_credit_days: None,
        }),
        ..party(
            BILLED,
            "Billed Buyer",
            ReservedGroup::SundryDebtors,
            "29PQRST1234U1Z",
            29,
        )
    };
    create(&mut api, billed);
    create(&mut api, plain(CASH, "Cash", ReservedGroup::CashInHand));
    post_sale(&mut api, 1, "INV/0001", BILLED, (29, 1_000_000));
    let _ = post(&mut api, "DN/0001", customer_note(BILLED, 29, 100_000));
    assert_eq!(
        open_of(&api, "DN/0001"),
        Some((date!(2026 - 11 - 10), SignedAmount::dr(Paise::new(118_000))))
    );
    assert_eq!(
        open_of(&api, "INV/0001").map(|b| b.1),
        Some(SignedAmount::dr(Paise::new(1_180_000)))
    );
    let mut credit = line(BILLED, SignedAmount::cr(Paise::new(118_000)));
    credit.bills = vec![BillAllocation {
        kind: BillRefKind::Against,
        name: "DN/0001".to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::cr(Paise::new(118_000)),
    }]
    .into();
    let mut receipt = invoice(
        BaseVoucherKind::Receipt,
        VoucherMode::AsVoucher,
        BILLED,
        None,
        vec![line(CASH, SignedAmount::dr(Paise::new(118_000))), credit],
    );
    receipt.party = None;
    receipt.id = VoucherId(3);
    receipt.date = date!(2026 - 11 - 20);
    ok(api.execute(Command::PostVoucher(receipt)));
    assert_eq!(open_of(&api, "DN/0001"), None);
    assert_eq!(
        open_of(&api, "INV/0001").map(|b| b.1),
        Some(SignedAmount::dr(Paise::new(1_180_000)))
    );
}

// derived: the note altered with the mark taken off is a debit note to a supplier, a purchase
// return. GSTR-1 of November then has no note table row for it and no debit note in Table 13's
// document count, and names it among the documents the user adds on the portal; GSTR-3B of
// November no longer counts it as an outward supply and reads it as a purchase return, which it
// cannot work out here because the party has no purchase numbered INV/0001 (the note's reference
// names a sale), so it shows no figure and says so naming the note.
#[test]
fn the_note_with_the_mark_taken_off_is_a_purchase_return_in_both_returns() {
    let (_dir, mut api) = company_file();
    post_sale(&mut api, 1, "INV/0001", KA_BUYER, (29, 1_000_000));
    let posted = post(&mut api, "DN/0001", customer_note(KA_BUYER, 29, 100_000));
    let gstin = gstin_of(COMPANY);
    let before = ok(api.gstr1(&gstin, november()));
    assert_eq!(before.gstr1.cdnr.len(), 1);
    assert_eq!(before.table13_notes, Vec::<String>::new());
    let mut altered = posted;
    altered.rare.customer_debit_note = false;
    ok(api.execute(Command::AlterVoucher(altered)));
    let after = ok(api.gstr1(&gstin, november()));
    assert_eq!(
        after.gstr1.cdnr,
        [] as [ledgerly_gst_formats::gstr1::CdnrParty; 0]
    );
    assert_eq!(
        after.gstr1.cdnur,
        [] as [ledgerly_gst_formats::gstr1::CdnurNote; 0]
    );
    assert!(
        after
            .gstr1
            .doc_issue
            .iter()
            .all(|d| d.doc_type != DocType::DebitNote)
    );
    assert_eq!(after.table13_notes.len(), 1);
    let why = refusal_3b(&api);
    assert!(why.contains("DN/0001"), "{why}");
    assert!(why.contains("no purchase of this supplier"), "{why}");
}

// derived: a purchase of 10 Widgets for 5,000.00 from the supplier on 3 November carries input tax
// of CGST 450.00 and SGST 450.00, claimable in 4(A)(5) of November. The same party is a customer
// too: a sale INV/0001 to it and a note on that sale, dated 10 November, with the same reference
// the supplier's bill carries. The note is an outward supply (3.1(a): 1,000.00 with 90.00 each)
// and never a return of the purchase: 4(A)(5) holds the purchase alone, 450.00 each, from voucher 3.
#[test]
fn the_input_credit_working_ignores_the_note() {
    let (_dir, mut api) = company_file();
    s23_fixture::classify_purchases(&mut api);
    post_sale(&mut api, 1, "INV/0001", SUPPLIER, (29, 1_000_000));
    let mut bought = Voucher {
        reference: Some("INV/0001".into()),
        reference_date: Some(date!(2026 - 11 - 03)),
        inventory_lines: s23_fixture::items(10, 500_000, PURCHASE).into(),
        ..invoice(
            BaseVoucherKind::Purchase,
            VoucherMode::ItemInvoice,
            SUPPLIER,
            Some(29),
            Vec::new(),
        )
    };
    bought.id = VoucherId(3);
    bought.date = date!(2026 - 11 - 03);
    let _ = post(&mut api, "PB/0001", bought);
    let _ = post(&mut api, "DN/0001", customer_note(SUPPLIER, 29, 100_000));
    let three_b = ok(api.gstr3b(&gstin_of(COMPANY), november()));
    assert_eq!(three_b.outward_taxable_value, Paise::new(100_000));
    assert_eq!(three_b.outward_vouchers, vec![VoucherId(2)]);
    assert_eq!(three_b.itc_vouchers, vec![VoucherId(3)]);
    assert_eq!(three_b.itc_all_other.central, Paise::new(45_000));
    assert_eq!(three_b.itc_all_other.state_ut, Paise::new(45_000));
    assert_eq!(three_b.itc_all_other.integrated, Paise::ZERO);
    assert_eq!(three_b.itc_not_claimable.central, Paise::ZERO);
}

/// A GSTR-2B file for November with one debit note from the Karnataka buyer, numbered like the
/// note's reference, dated 10 November, 1,000.00 taxable with 90.00 CGST and 90.00 SGST.
fn file_2b() -> String {
    format!(
        r#"{{"data":{{"gstin":"{company}","rtnprd":"112026","version":"1.0","gendt":"21-11-2026",
"chksum":"x","docdata":{{"cdnr":[{{"ctin":"{ctin}","trdnm":"Ka Buyer","supprd":"112026",
"nt":[{{"ntnum":"INV/0001","typ":"D","dt":"10-11-2026","val":1180,"pos":"29","rev":"N",
"itcavl":"Y","items":[{{"num":1,"rt":18,"txval":1000,"igst":0,"cgst":90,"sgst":90,"cess":0}}]}}]}}]}}}}}}"#,
        company = gstin_of(COMPANY).as_str(),
        ctin = gstin_of(s23_fixture::KA_BUYER_GSTIN).as_str(),
    )
}

// derived: the 2B file holds a debit note from the Karnataka buyer numbered INV/0001. The books
// hold only our own note to that buyer, which carries the reference INV/0001 and the same amounts;
// it is our outward document and not the buyer's, so no voucher pairs with the portal document and
// its row says it is not in the books.
#[test]
fn the_2b_matching_ignores_the_note() {
    let (_dir, mut api) = company_file();
    post_sale(&mut api, 1, "INV/0001", KA_BUYER, (29, 1_000_000));
    let _ = post(&mut api, "DN/0001", customer_note(KA_BUYER, 29, 100_000));
    let gstin = gstin_of(COMPANY);
    let imported = api
        .import_gstr2b(&gstin, november(), "gstr2b-nov.json", &file_2b())
        .unwrap();
    assert_eq!(imported, Outcome::Value(1));
    let rec = ok(api.gstr2b_reconciliation(&gstin, november()));
    assert_eq!(rec.rows.len(), 1);
    assert_eq!(rec.rows[0].doc_number, "INV/0001");
    assert_eq!(rec.rows[0].state, ReconState::NotInBooks);
    assert_eq!(rec.rows[0].voucher, None);
}
