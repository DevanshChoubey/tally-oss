//! Round s110: a GSTR-1 recorded as filed, and the amendment tables 9A, 9C, 10 and 11(II) worked
//! out by comparing the books with it.
//!
//! Provenance: `derived`, by hand, beside each case. Sources, opened 2026-12-21: the GSTR-1 user
//! guide, steps 13 to 20
//! (<https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm>):
//! a revised number, date and details; the place of supply of a large consumer invoice and of an
//! advance cannot be amended; "you have to pay the tax in this tax period only on the differential
//! liability". The offline tool's guide
//! (<https://tutorial.gst.gov.in/downloads/invoiceuploadofflineutility.pdf>): the recipient's GSTIN
//! is not amendable in that tool. The Table 10 help page
//! (<https://tutorial.gst.gov.in/contextualhelp/Einv/B2CSA.htm>): "can be amended only once". CGST
//! Act s.37(3) as amended by the Finance Act 2022, s.103: 30 November after the year, or the annual
//! return when earlier. Tax is 18 per cent: IGST 18 between States, CGST 9 and SGST 9 within
//! Karnataka.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::collections::BTreeMap;

use ledgerly_api::{ADVANCE_KEY, AmendmentTables, Api, Command, FiledGstr1, gstr1_amendments_text};
use ledgerly_core::{Clock, Date, DrCr, LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId};
use ledgerly_gst::gstr1_amend::{AmendmentRequest, Amounts, amendment_tables, last_day_to_amend};
use ledgerly_gst::pack::load_pack;
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, LedgerLine, RegistrationType,
    ReservedGroup, Voucher, VoucherMode,
};
use s23_fixture::{
    COMPANY, KA_BUYER, MH_BUYER, SALES, gstin_of, invoice, items, note_of, ok, party, plain,
};
use time::macros::{date, datetime};

const WALK_IN: LedgerId = LedgerId(50);
const BILLED: LedgerId = LedgerId(51);
const CASH: LedgerId = LedgerId(52);

fn month(first: Date) -> Period {
    let last = first
        .replace_day(28)
        .unwrap()
        .checked_add(time::Duration::days(4))
        .unwrap()
        .replace_day(1)
        .unwrap()
        .previous_day()
        .unwrap();
    Period::new(first, last).unwrap()
}

fn october() -> Period {
    month(date!(2026 - 10 - 01))
}

fn november() -> Period {
    month(date!(2026 - 11 - 01))
}

fn december() -> Period {
    month(date!(2026 - 12 - 01))
}

const ON_NOVEMBER: Date = date!(2026 - 12 - 10);

fn p(paise: i64) -> Paise {
    Paise::new(paise)
}

/// The shared company with an unregistered Maharashtra buyer, a bill-wise Karnataka buyer and cash,
/// on 20 January 2028 (so every filing date used is past).
fn file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = s23_fixture::company_file();
    api.set_clock(Clock::Fixed(datetime!(2028-01-20 12:00 UTC)));
    let debtor = ReservedGroup::SundryDebtors;
    let mut walk_in = party(WALK_IN, "Walk-in Buyer", debtor, "27RSTUV3456W1Z", 27);
    let details = walk_in.party.as_mut().unwrap();
    details.registration = RegistrationType::Unregistered;
    details.gstin = None;
    ok(api.execute(Command::CreateLedger(walk_in)));
    let mut billed = party(BILLED, "Billed Buyer", debtor, "29FGHIJ5678K1Z", 29);
    billed.bill_wise = Some(BillWiseConfig {
        default_credit_days: Some(30),
    });
    ok(api.execute(Command::CreateLedger(billed)));
    let cash = plain(CASH, "Petty cash", ReservedGroup::CashInHand);
    ok(api.execute(Command::CreateLedger(cash)));
    (dir, api)
}

/// A sale of `amount` paise to `buyer`, place of supply `pos`, on 5 October 2026.
fn sale(id: u64, number: &str, buyer: LedgerId, pos: u8, amount: i64) -> Voucher {
    let mut v = Voucher {
        inventory_lines: items(1, amount, SALES).into(),
        ..invoice(
            BaseVoucherKind::Sales,
            VoucherMode::ItemInvoice,
            buyer,
            Some(pos),
            Vec::new(),
        )
    };
    v.id = VoucherId(id);
    v.number = Some(number.to_owned().into());
    v
}

fn taxed(api: &Api, mut v: Voucher) -> Voucher {
    let built = ok(api.invoice_gst(&v));
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    v
}

fn post(api: &mut Api, v: Voucher) {
    let v = taxed(api, v);
    ok(api.execute(Command::PostVoucher(v)));
}

fn alter(api: &mut Api, v: Voucher) {
    let v = taxed(api, v);
    ok(api.execute(Command::AlterVoucher(v)));
}

fn record(api: &mut Api, period: Period, on: Date, with: Option<bool>) -> FiledGstr1 {
    ok(api.record_gstr1_filed(&gstin_of(COMPANY), period, on, with))
}

fn november_tables(api: &Api) -> AmendmentTables {
    ok(api.gstr1_amendments(&gstin_of(COMPANY), november(), ON_NOVEMBER))
}

fn refusal<T: std::fmt::Debug>(out: Outcome<T>) -> String {
    match out {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(v) => panic!("expected a refusal, got {v:?}"),
    }
}

#[test]
fn an_altered_invoice_is_one_row_of_9a_with_the_difference_in_tax() {
    // derived: S/1 to Maharashtra, 10,000.00 + IGST 1,800.00 = 11,800.00, filed in October. Then
    // raised to 12,000.00 + IGST 2,160.00 = 14,160.00; it keeps its number, as an invoice here
    // does. S/2 is untouched.
    // Difference: taxable 2,000.00, IGST 360.00.
    let (_dir, mut api) = file();
    post(&mut api, sale(1, "S/1", MH_BUYER, 27, 1_000_000));
    post(&mut api, sale(2, "S/2", KA_BUYER, 29, 500_000));
    let filed = record(&mut api, october(), date!(2026 - 11 - 10), None);
    assert_eq!(filed.tables.documents.len(), 2);
    let same = november_tables(&api);
    assert!(same.amendments.is_empty() && same.issues.is_empty());
    assert_eq!(same.compared, vec![october()]);

    alter(&mut api, sale(1, "S/1", MH_BUYER, 27, 1_200_000));
    let t = november_tables(&api);
    assert!(t.issues.is_empty(), "{:?}", t.issues);
    assert_eq!(t.amendments.rows.len(), 0);
    assert_eq!(t.amendments.documents.len(), 1);
    let row = &t.amendments.documents[0];
    assert_eq!(row.table(), "9A");
    assert_eq!(row.period, october());
    assert_eq!(
        (row.filed.number.as_str(), row.filed.value),
        ("S/1", p(1_180_000))
    );
    assert_eq!(
        (row.amended.number.as_str(), row.amended.value),
        ("S/1", p(1_416_000))
    );
    let difference = Amounts {
        taxable: p(200_000),
        igst: p(36_000),
        ..Amounts::default()
    };
    assert_eq!(t.differential().unwrap(), difference);
    let text = gstr1_amendments_text(&t).unwrap();
    assert!(text.contains("9A\t2026-10-01 to 2026-10-31\tamended\t27RSTUV3456W1Z"));
    assert!(text.contains("\t2000.00\t360.00\t0.00\t0.00\t0.00\n"));
}

#[test]
fn a_filed_number_the_books_do_not_have_is_amended_in_9a() {
    // derived: Table 9A has the original and the revised number of a document. An invoice saved
    // here keeps its number, so the difference is made in the filed copy: the return was filed with
    // S/1X and the books have S/1, both 10,000.00 + IGST 1,800.00. Only the number changes, so the
    // tax does not.
    let (_dir, mut api) = file();
    post(&mut api, sale(1, "S/1", MH_BUYER, 27, 1_000_000));
    let mut filed = record(&mut api, october(), date!(2026 - 11 - 10), None);
    "S/1X".clone_into(&mut filed.tables.documents[0].number);
    let (gstin, annual) = (gstin_of(COMPANY), BTreeMap::new());
    let ask = AmendmentRequest {
        gstin: &gstin,
        period: november(),
        on: ON_NOVEMBER,
        filed: &[filed],
        annual: &annual,
    };
    let pack = load_pack(include_str!("../../ledgerly-gst/packs/rates-slabs.toml")).unwrap();
    let Outcome::Value(t) = amendment_tables(&ok(api.books()), &pack, ask).unwrap() else {
        panic!("a value");
    };
    assert!(t.issues.is_empty(), "{:?}", t.issues);
    assert_eq!(t.amendments.documents.len(), 1);
    let row = &t.amendments.documents[0];
    assert_eq!(row.table(), "9A");
    assert_eq!(
        (row.filed.number.as_str(), row.amended.number.as_str()),
        ("S/1X", "S/1")
    );
    assert_eq!(row.amended.value, p(1_180_000));
    assert_eq!(t.differential().unwrap(), Amounts::default());
}

#[test]
fn an_altered_credit_note_is_in_9c_and_lowers_the_difference() {
    // derived: a credit note of 1,000.00 + IGST 180.00 filed, then raised to 1,500.00 + IGST
    // 270.00. A credit note lowers the liability, so the difference is -500.00 and -90.00.
    let (_dir, mut api) = file();
    post(&mut api, sale(1, "S/1", MH_BUYER, 27, 1_000_000));
    let note = |amount| {
        let mut v = note_of(BaseVoucherKind::CreditNote, MH_BUYER, Some(27), 1, amount);
        v.id = VoucherId(2);
        v.number = Some("CN/1".to_owned().into());
        v.reference = Some("S/1".to_owned().into());
        v
    };
    post(&mut api, note(100_000));
    let _ = record(&mut api, october(), date!(2026 - 11 - 10), None);
    alter(&mut api, note(150_000));
    let t = november_tables(&api);
    assert!(t.issues.is_empty(), "{:?}", t.issues);
    assert_eq!(t.amendments.documents.len(), 1);
    assert_eq!(t.amendments.documents[0].table(), "9C");
    let d = t.differential().unwrap();
    assert_eq!((d.taxable, d.igst), (p(-50_000), p(-9_000)));
}

#[test]
fn table_10_lists_the_whole_place_and_takes_only_one_amendment() {
    // derived: two consumer sales to Maharashtra, 1,000.00 and 2,000.00: Table 7 row 3,000.00 with
    // IGST 540.00. The first becomes 1,500.00: 3,500.00 with IGST 630.00. After those are filed in
    // November, a further change cannot be amended again.
    let (_dir, mut api) = file();
    post(&mut api, sale(1, "S/1", WALK_IN, 27, 100_000));
    post(&mut api, sale(2, "S/2", WALK_IN, 27, 200_000));
    let _ = record(&mut api, october(), date!(2026 - 11 - 10), None);
    alter(&mut api, sale(1, "S/1", WALK_IN, 27, 150_000));
    let t = november_tables(&api);
    assert!(t.issues.is_empty(), "{:?}", t.issues);
    assert_eq!(t.amendments.documents.len(), 0);
    assert_eq!(t.amendments.rows.len(), 1);
    let row = &t.amendments.rows[0];
    assert_eq!((row.table_code(), row.place.get()), ("10", 27));
    let figures = |r: &ledgerly_gst::gstr1_amend::RateAmounts| (r.amounts.taxable, r.amounts.igst);
    assert_eq!(figures(&row.filed[0]), (p(300_000), p(54_000)));
    assert_eq!(figures(&row.amended[0]), (p(350_000), p(63_000)));

    // The user must say whether they were filed; when they were, they are not listed again.
    let gstin = gstin_of(COMPANY);
    let why = refusal(
        api.record_gstr1_filed(&gstin, november(), ON_NOVEMBER, None)
            .unwrap(),
    );
    assert!(
        why.contains("whether the amendment tables were filed"),
        "{why}"
    );
    let kept = record(&mut api, november(), ON_NOVEMBER, Some(true));
    assert_eq!(kept.amendments, t.amendments);
    let on = date!(2027 - 01 - 10);
    let next = ok(api.gstr1_amendments(&gstin, december(), on));
    assert!(
        next.amendments.is_empty() && next.issues.is_empty(),
        "{next:?}"
    );
    alter(&mut api, sale(2, "S/2", WALK_IN, 27, 210_000));
    let again = ok(api.gstr1_amendments(&gstin, december(), on));
    assert!(again.amendments.is_empty());
    assert_eq!(again.issues.len(), 1);
    assert!(again.issues[0].reason.contains("only one amendment"));
}

#[test]
fn amendments_left_out_of_a_return_stay_for_the_next() {
    // derived: the difference of the first test, recorded as not filed in November, is still the
    // difference in December.
    let (_dir, mut api) = file();
    post(&mut api, sale(1, "S/1", MH_BUYER, 27, 1_000_000));
    let _ = record(&mut api, october(), date!(2026 - 11 - 10), None);
    alter(&mut api, sale(1, "S/1", MH_BUYER, 27, 1_200_000));
    let first = november_tables(&api);
    let _ = record(&mut api, november(), ON_NOVEMBER, Some(false));
    let next = ok(api.gstr1_amendments(&gstin_of(COMPANY), december(), date!(2027 - 01 - 10)));
    assert_eq!(next.amendments, first.amendments);
}

#[test]
fn a_consumer_sale_moved_to_another_state_takes_the_old_place_to_nil() {
    // derived: a sale of 1,000.00 to Maharashtra (IGST 180.00) is found to be a Karnataka supply
    // (CGST 90.00 + SGST 90.00). The old place is saved with 0 values and the new one is added.
    let (_dir, mut api) = file();
    post(&mut api, sale(1, "S/1", WALK_IN, 27, 100_000));
    let _ = record(&mut api, october(), date!(2026 - 11 - 10), None);
    alter(&mut api, sale(1, "S/1", WALK_IN, 29, 100_000));
    let t = november_tables(&api);
    assert!(t.issues.is_empty(), "{:?}", t.issues);
    let places: Vec<u8> = t.amendments.rows.iter().map(|r| r.place.get()).collect();
    assert_eq!(places, vec![27, 29]);
    assert_eq!(t.amendments.rows[0].amended[0].amounts, Amounts::default());
    assert_eq!(t.amendments.rows[1].filed.len(), 0);
    let difference = Amounts {
        igst: p(-18_000),
        cgst: p(9_000),
        sgst: p(9_000),
        ..Amounts::default()
    };
    assert_eq!(t.differential().unwrap(), difference);
}

#[test]
fn a_place_already_amended_to_nil_is_not_reported_again() {
    // derived: the move of the test above, filed in November with 0 values at Maharashtra. In
    // December the books and what was last filed agree (nothing at Maharashtra, 1,000.00 at
    // Karnataka), so there is no row and nothing to name.
    let (_dir, mut api) = file();
    post(&mut api, sale(1, "S/1", WALK_IN, 27, 100_000));
    let _ = record(&mut api, october(), date!(2026 - 11 - 10), None);
    alter(&mut api, sale(1, "S/1", WALK_IN, 29, 100_000));
    let _ = record(&mut api, november(), ON_NOVEMBER, Some(true));
    let next = ok(api.gstr1_amendments(&gstin_of(COMPANY), december(), date!(2027 - 01 - 10)));
    assert!(next.amendments.is_empty(), "{:?}", next.amendments);
    assert!(next.issues.is_empty(), "{:?}", next.issues);
}

#[test]
fn what_the_portal_does_not_take_is_named_and_left_out() {
    // derived from the sources above. S/2 (1,20,000.00 to a consumer in another State, over the
    // Rs 1 lakh of Table 5) has another place of supply; S/3 is cancelled. Neither is an amendment,
    // and each is named. Since round s111 two more are not refused (sources read 2026-12-25): S/1
    // now names another recipient, which Table 9A takes (FORM GSTR-1 Table 9 has a revised GSTIN;
    // the GSTR-1A FAQ: a recipient's GSTIN is amended "only through GSTR 1 of the following tax
    // periods"); and S/4 was not filed, so it is a late document of this return (portal FAQ 11:
    // "adding any missed invoice").
    let (_dir, mut api) = file();
    post(&mut api, sale(1, "S/1", MH_BUYER, 27, 1_000_000));
    post(&mut api, sale(2, "S/2", WALK_IN, 27, 12_000_000));
    post(&mut api, sale(3, "S/3", KA_BUYER, 29, 300_000));
    let _ = record(&mut api, october(), date!(2026 - 11 - 10), None);
    alter(&mut api, sale(1, "S/1", KA_BUYER, 27, 1_000_000));
    alter(&mut api, sale(2, "S/2", WALK_IN, 24, 12_000_000));
    ok(api.execute(Command::CancelVoucher(VoucherId(3))));
    post(&mut api, sale(4, "S/4", MH_BUYER, 27, 400_000));
    let t = november_tables(&api);
    assert_eq!(t.amendments.documents.len(), 1);
    let row = &t.amendments.documents[0];
    assert_eq!(row.table(), "9A");
    assert_ne!(row.filed.recipient, row.amended.recipient);
    assert_eq!(t.amendments.late.len(), 1);
    assert_eq!(t.amendments.late[0].table(), "4");
    assert_eq!(t.amendments.late[0].document.number, "S/4");
    let told = |id: u64, words: &str| {
        t.issues
            .iter()
            .any(|i| i.voucher == Some(VoucherId(id)) && i.reason.contains(words))
    };
    assert_eq!(t.issues.len(), 2, "{:?}", t.issues);
    assert!(told(2, "another place of supply"));
    assert!(told(3, "is cancelled in the books"));
    let text = gstr1_amendments_text(&t).unwrap();
    assert!(
        !text.contains("\nchange\t"),
        "no total while something is left out"
    );
}

#[test]
fn a_large_invoice_lowered_into_table_7_holds_table_10_back() {
    // derived: S/1 (1,20,000.00, Table 5) lowered to 50,000.00 belongs in Table 7. It is still
    // filed in Table 5, so a Table 10 row with it would count it twice.
    let (_dir, mut api) = file();
    post(&mut api, sale(1, "S/1", WALK_IN, 27, 12_000_000));
    let _ = record(&mut api, october(), date!(2026 - 11 - 10), None);
    alter(&mut api, sale(1, "S/1", WALK_IN, 27, 5_000_000));
    let t = november_tables(&api);
    assert!(t.amendments.is_empty());
    assert_eq!(t.issues.len(), 1);
    assert!(t.issues[0].reason.contains("Table 10 is held back"));
}

/// The receipt of an advance of `amount` paise from the Karnataka buyer on 10 October 2026, for a
/// service at 18 per cent, place of supply Karnataka.
fn advance(amount: i64, details: &str) -> Voucher {
    let line = |ledger, side, bills: Vec<BillAllocation>| LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount: SignedAmount {
            amount: p(amount),
            side,
        },
        bills: bills.into(),
        cost: Vec::new().into(),
    };
    let bill = BillAllocation {
        kind: BillRefKind::Advance,
        name: "ADV-1".to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::cr(p(amount)),
    };
    let lines = vec![
        line(CASH, DrCr::Dr, Vec::new()),
        line(BILLED, DrCr::Cr, vec![bill]),
    ];
    let mut v = invoice(
        BaseVoucherKind::Receipt,
        VoucherMode::AsVoucher,
        BILLED,
        None,
        lines,
    );
    v.id = VoucherId(9);
    v.party = None;
    v.date = date!(2026 - 10 - 10);
    v.rare
        .extra
        .insert(ADVANCE_KEY.to_owned(), details.to_owned());
    v
}

#[test]
fn an_altered_advance_is_in_table_11_part_ii() {
    // derived: 11,800.00 with the tax in it is 10,000.00 + CGST 900.00 + SGST 900.00; altered to
    // 23,600.00 it is 20,000.00 + 1,800.00 + 1,800.00. The difference is 10,000.00, 900.00, 900.00.
    let (_dir, mut api) = file();
    let details = "services;18;29";
    ok(api.execute(Command::PostVoucher(advance(1_180_000, details))));
    let _ = record(&mut api, october(), date!(2026 - 11 - 10), None);
    let mut raised = advance(2_360_000, details);
    // A saved receipt keeps the number it was given.
    raised
        .number
        .clone_from(&ok(api.books()).vouchers.get(&raised.id).unwrap().number);
    ok(api.execute(Command::AlterVoucher(raised)));
    let t = november_tables(&api);
    assert!(t.issues.is_empty(), "{:?}", t.issues);
    assert_eq!(t.amendments.rows.len(), 1);
    assert_eq!(t.amendments.rows[0].table_code(), "11(II) 11A");
    let difference = Amounts {
        taxable: p(1_000_000),
        cgst: p(90_000),
        sgst: p(90_000),
        ..Amounts::default()
    };
    assert_eq!(t.differential().unwrap(), difference);
}

#[test]
fn the_time_limit_is_30_november_or_the_annual_return_when_earlier() {
    // derived from s.37(3): October 2026 is in 2026-27, so the limit is 30 November 2027. The
    // return for October 2027 filed on that day is in time, a day later is not; the return for
    // November 2027 cannot be furnished before 1 December, so it never is.
    let limit = date!(2027 - 11 - 30);
    assert_eq!(last_day_to_amend(october(), None).unwrap(), limit);
    let early = date!(2027 - 11 - 05);
    assert_eq!(last_day_to_amend(october(), Some(early)).unwrap(), early);
    let (_dir, mut api) = file();
    let gstin = gstin_of(COMPANY);
    post(&mut api, sale(1, "S/1", MH_BUYER, 27, 1_000_000));
    let _ = record(&mut api, october(), date!(2026 - 11 - 10), None);
    alter(&mut api, sale(1, "S/1", MH_BUYER, 27, 1_200_000));
    let october_27 = month(date!(2027 - 10 - 01));
    let listed = |api: &Api, period, on| {
        let t = ok(api.gstr1_amendments(&gstin, period, on));
        (t.amendments.documents.len(), t.issues.len())
    };
    assert_eq!(listed(&api, october_27, limit), (1, 0));
    assert_eq!(listed(&api, october_27, date!(2027 - 12 - 01)), (0, 1));
    assert_eq!(listed(&api, month(date!(2027 - 11 - 01)), limit), (0, 1));
    // The annual return of 2026-27 filed on 5 November 2027 ends it earlier.
    ok(api.record_annual_return_filed(&gstin, 2026, Some(early)));
    assert_eq!(listed(&api, october_27, date!(2027 - 11 - 11)), (0, 1));
    assert_eq!(listed(&api, october_27, early), (1, 0));
    ok(api.record_annual_return_filed(&gstin, 2026, None));
    assert_eq!(listed(&api, october_27, date!(2027 - 11 - 11)), (1, 0));
}

#[test]
fn a_record_is_made_oldest_first_and_withdrawn_newest_first() {
    let (_dir, mut api) = file();
    let gstin = gstin_of(COMPANY);
    post(&mut api, sale(1, "S/1", MH_BUYER, 27, 1_000_000));
    // Nothing recorded: nothing to compare with.
    let none = api
        .gstr1_amendments(&gstin, november(), ON_NOVEMBER)
        .unwrap();
    assert!(refusal(none).contains("no earlier GSTR-1 is recorded"));
    // Not before the period has ended.
    let early = api.record_gstr1_filed(&gstin, october(), date!(2026 - 10 - 31), None);
    assert!(refusal(early.unwrap()).contains("after its period ends"));
    let _ = record(&mut api, october(), date!(2026 - 11 - 10), None);
    let twice = api.record_gstr1_filed(&gstin, october(), date!(2026 - 11 - 10), None);
    assert!(refusal(twice.unwrap()).contains("already recorded"));
    let _ = record(&mut api, november(), ON_NOVEMBER, None);
    let filed: Vec<Period> = api
        .gstr1_filed(&gstin)
        .unwrap()
        .iter()
        .map(|f| f.period)
        .collect();
    assert_eq!(filed, vec![october(), november()]);
    let older = api.withdraw_gstr1_filed(&gstin, october()).unwrap();
    assert!(refusal(older).contains("withdraw that first"));
    ok(api.withdraw_gstr1_filed(&gstin, november()));
    ok(api.withdraw_gstr1_filed(&gstin, october()));
    assert_eq!(api.gstr1_filed(&gstin).unwrap().len(), 0);
}

#[test]
fn a_filed_invoice_is_not_moved_to_another_period_but_a_consumer_sale_is() {
    // derived: S/1, 10,000.00 + IGST 1,800.00, is in October's GSTR-1. Dated 2 November it would be
    // in November's too, and its 1,800.00 declared twice. Within October its date can be amended. S/2, to a
    // consumer, is only part of October's Table 7: 1,000.00 there goes to nil in Table 10.
    let (_dir, mut api) = file();
    post(&mut api, sale(1, "S/1", MH_BUYER, 27, 1_000_000));
    post(&mut api, sale(2, "S/2", WALK_IN, 27, 100_000));
    let _ = record(&mut api, october(), date!(2026 - 11 - 10), None);
    let dated = |mut v: Voucher, on: Date| {
        v.date = on;
        v
    };
    let moved = dated(
        sale(1, "S/1", MH_BUYER, 27, 1_000_000),
        date!(2026 - 11 - 02),
    );
    let moved = taxed(&api, moved);
    let why = refusal(api.execute(Command::AlterVoucher(moved)).unwrap());
    assert!(why.contains("a second time"), "{why}");
    alter(
        &mut api,
        dated(
            sale(1, "S/1", MH_BUYER, 27, 1_000_000),
            date!(2026 - 10 - 06),
        ),
    );
    alter(
        &mut api,
        dated(sale(2, "S/2", WALK_IN, 27, 100_000), date!(2026 - 11 - 02)),
    );
    let t = november_tables(&api);
    assert!(t.issues.is_empty(), "{:?}", t.issues);
    assert_eq!(t.amendments.documents.len(), 1);
    assert_eq!(
        t.amendments.documents[0].amended.date,
        date!(2026 - 10 - 06)
    );
    assert_eq!(t.amendments.rows.len(), 1);
    assert_eq!(t.amendments.rows[0].amended[0].amounts, Amounts::default());
    assert!(
        t.notes.iter().any(|n| n.contains("GSTR-3B")),
        "{:?}",
        t.notes
    );
}
