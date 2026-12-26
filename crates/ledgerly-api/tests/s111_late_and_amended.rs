//! Round s111: an invoice left out of a filed GSTR-1, a recipient corrected after filing, the change
//! both make to the GSTR-3B of the return they go in, and the same as a GSTR-1A.
//!
//! Provenance: `derived`, by hand, beside each case. Sources, read 2026-12-25: FORM GSTR-3B
//! instruction 3, "Amendment in any details to be adjusted and not shown separately", and FORM
//! GSTR-1 Table 9, which has the GSTIN under both the original and the revised details (CGST Rules
//! Part B, <https://cbic-gst.gov.in/pdf/CGST-Rules-2017-Part-B-Forms.pdf>); the portal's FAQ 11 on
//! GSTR-1, "for amendment or for adding any missed invoice" until 30 November after the year;
//! Notification 12/2024-Central Tax (CGST Rule 59(1), proviso, and the instructions of FORM
//! GSTR-1A,
//! <https://gstcouncil.gov.in/sites/default/files/2024-09/central-tax-12-2024-11072024.pdf>). Tax is
//! 18 per cent: IGST 18 between States, CGST 9 and SGST 9 within Karnataka.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command, gstr1_amendments_text};
use ledgerly_core::{Clock, Date, LedgerId, Outcome, Paise, Period, VoucherId};
use ledgerly_gst::gstr1_amend::Amounts;
use ledgerly_model::{BaseVoucherKind, ReservedGroup, Voucher};
use s23_fixture::{COMPANY, KA_BUYER, MH_BUYER, gstin_of, note_of, ok, party};
use time::macros::{date, datetime};

const OTHER_BUYER: LedgerId = LedgerId(50);
const NOVEMBER_FILED: Date = date!(2026 - 12 - 10);

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

fn december() -> Period {
    Period::new(date!(2026 - 12 - 01), date!(2026 - 12 - 31)).unwrap()
}

/// The shared company with a second registered Maharashtra buyer, on 15 December 2026.
fn file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = s23_fixture::company_file();
    api.set_clock(Clock::Fixed(datetime!(2026-12-15 12:00 UTC)));
    ok(api.execute(Command::CreateLedger(party(
        OTHER_BUYER,
        "Other Buyer",
        ReservedGroup::SundryDebtors,
        "27FGHIJ5678K1Z",
        27,
    ))));
    (dir, api)
}

fn sale(id: u64, buyer: LedgerId, pos: u8, on: Date, amount: i64) -> Voucher {
    let mut v = note_of(BaseVoucherKind::Sales, buyer, Some(pos), 1, amount);
    v.id = VoucherId(id);
    v.date = on;
    v.number = Some(format!("S/{id}").into());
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

/// October's GSTR-3B, filed on 15 December, the day of the clock, with the books as they are now.
/// What changes later is a short payment of October (CGST Act s.37(3)), and is in a later return.
fn october_3b_filed(api: &mut Api) {
    ok(api.mark_gstr3b_filed(&gstin_of(COMPANY), october(), date!(2026 - 12 - 15)));
}

/// October's GSTR-1 filed on 10 November with S/1 (10,000.00 to Maharashtra), and S/2 (5,000.00
/// within Karnataka) in November.
fn october_filed() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = file();
    post(
        &mut api,
        sale(1, MH_BUYER, 27, date!(2026 - 10 - 05), 1_000_000),
    );
    post(
        &mut api,
        sale(2, KA_BUYER, 29, date!(2026 - 11 - 05), 500_000),
    );
    let _ = ok(api.record_gstr1_filed(&gstin_of(COMPANY), october(), date!(2026 - 11 - 10), None));
    (dir, api)
}

#[test]
fn a_company_that_records_no_return_has_nothing_from_earlier_ones() {
    let (_dir, api) = file();
    let e = api.earlier_returns(&gstin_of(COMPANY), november()).unwrap();
    assert!(e.is_empty(), "{e:?}");
}

#[test]
fn an_invoice_left_out_goes_in_the_next_return_and_its_gstr_3b() {
    // derived: S/3 of 20 October, 2,000.00 within Karnataka (CGST 180.00 + SGST 180.00), entered
    // after October was filed. November has S/2: 5,000.00, 450.00 + 450.00. So GSTR-1 of November
    // adds S/3 to Table 4, and 3.1(a) is 7,000.00 with 630.00 + 630.00.
    let (_dir, mut api) = october_filed();
    october_3b_filed(&mut api);
    post(
        &mut api,
        sale(3, KA_BUYER, 29, date!(2026 - 10 - 20), 200_000),
    );
    let gstin = gstin_of(COMPANY);
    let t = ok(api.gstr1_amendments(&gstin, november(), NOVEMBER_FILED));
    assert!(t.issues.is_empty(), "{:?}", t.issues);
    assert_eq!(t.amendments.documents.len(), 0);
    assert_eq!(t.amendments.late.len(), 1);
    assert_eq!(t.amendments.late[0].table(), "4");
    assert_eq!(t.amendments.late[0].period, october());
    assert_eq!(
        t.differential().unwrap(),
        Amounts {
            taxable: Paise::new(200_000),
            cgst: Paise::new(18_000),
            sgst: Paise::new(18_000),
            ..Amounts::default()
        }
    );
    assert!(
        gstr1_amendments_text(&t)
            .unwrap()
            .contains("4\t2026-10-01 to 2026-10-31\tlate\t")
    );

    let w = ok(api.gstr3b(&gstin, november()));
    assert_eq!(w.outward_taxable_value, Paise::new(700_000));
    assert_eq!(w.outward_tax.central, Paise::new(63_000));
    assert_eq!(w.outward_tax.state_ut, Paise::new(63_000));
    // GSTR-1's own tables of November hold S/2 only, and the two agree on it.
    let ret = ok(api.gstr1(&gstin, november()));
    let earlier = api.earlier_returns(&gstin, november()).unwrap();
    assert_eq!((earlier.entries, earlier.left_out), (1, 0));
    let agreed = ok(ret.taxable_vs_gstr3b_of_period(&w, &earlier));
    assert_eq!(agreed.gstr1, Paise::new(500_000));
    assert_eq!(agreed.gstr3b, Paise::new(500_000));

    // Filed with S/3 in it: December has nothing left, November keeps what it filed, and S/3 can no
    // longer move to another period.
    let _ = ok(api.record_gstr1_filed(&gstin, november(), NOVEMBER_FILED, Some(true)));
    let next = api.earlier_returns(&gstin, december()).unwrap();
    assert!(next.is_empty(), "{next:?}");
    let w = ok(api.gstr3b(&gstin, november()));
    assert_eq!(w.outward_taxable_value, Paise::new(700_000));
    let moved = taxed(&api, sale(3, KA_BUYER, 29, date!(2026 - 12 - 01), 200_000));
    match api.execute(Command::AlterVoucher(moved)).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("a second time"), "{}", u.reason),
        Outcome::Value(_) => panic!("a filed document was moved to another period"),
    }
}

#[test]
fn another_recipient_is_an_amendment_with_no_change_in_tax() {
    // derived: S/1 was filed with the wrong Maharashtra buyer. Table 9A has the invoice with its
    // revised GSTIN; value and IGST stay, so 3.1(a) of November is S/2 alone: 5,000.00.
    let (_dir, mut api) = october_filed();
    let right = taxed(
        &api,
        sale(1, OTHER_BUYER, 27, date!(2026 - 10 - 05), 1_000_000),
    );
    ok(api.execute(Command::AlterVoucher(right)));
    let gstin = gstin_of(COMPANY);
    let t = ok(api.gstr1_amendments(&gstin, november(), NOVEMBER_FILED));
    assert!(t.issues.is_empty(), "{:?}", t.issues);
    let row = &t.amendments.documents[0];
    assert_eq!(row.table(), "9A");
    assert_ne!(row.filed.recipient, row.amended.recipient);
    assert_eq!(t.differential().unwrap(), Amounts::default());
    assert!(
        t.notes.iter().any(|n| n.contains("on the portal")),
        "{:?}",
        t.notes
    );
    let w = ok(api.gstr3b(&gstin, november()));
    assert_eq!(w.outward_taxable_value, Paise::new(500_000));
    assert_eq!(w.outward_tax.integrated, Paise::ZERO);
}

#[test]
fn a_higher_inter_state_invoice_adds_its_difference_and_holds_table_3_2() {
    // derived: S/1 filed at 10,000.00 (IGST 1,800.00) is now 12,000.00 (2,160.00). November's
    // 3.1(a): 5,000.00 + 2,000.00 = 7,000.00; IGST 360.00; CGST and SGST 450.00 each from S/2.
    let (_dir, mut api) = october_filed();
    october_3b_filed(&mut api);
    let more = taxed(
        &api,
        sale(1, MH_BUYER, 27, date!(2026 - 10 - 05), 1_200_000),
    );
    ok(api.execute(Command::AlterVoucher(more)));
    let w = ok(api.gstr3b(&gstin_of(COMPANY), november()));
    assert_eq!(w.outward_taxable_value, Paise::new(700_000));
    assert_eq!(w.outward_tax.integrated, Paise::new(36_000));
    assert_eq!(w.outward_tax.central, Paise::new(45_000));
    assert!(matches!(w.inter_state_supplies, Outcome::Unsupported(_)));
}

#[test]
fn gstr_1a_adds_the_invoice_left_out_and_refuses_another_recipient() {
    // derived: before GSTR-3B of October is filed, S/3 is added in Table 4 of its GSTR-1A
    // (instructions, Tables 4A to 9B); S/1's new recipient is not taken there (instruction 4).
    let (_dir, mut api) = october_filed();
    post(
        &mut api,
        sale(3, KA_BUYER, 29, date!(2026 - 10 - 20), 200_000),
    );
    let right = taxed(
        &api,
        sale(1, OTHER_BUYER, 27, date!(2026 - 10 - 05), 1_000_000),
    );
    ok(api.execute(Command::AlterVoucher(right)));
    let gstin = gstin_of(COMPANY);
    let t = ok(api.gstr1a_tables(&gstin, october()));
    assert_eq!(t.amendments.late.len(), 1);
    assert_eq!(t.amendments.late[0].document.number, "S/3");
    assert_eq!(t.amendments.documents.len(), 0);
    assert_eq!(t.issues.len(), 1, "{:?}", t.issues);
    assert_eq!(t.issues[0].voucher, Some(VoucherId(1)));
    assert!(t.issues[0].reason.contains("GSTR-1A does not take"));
    // November's GSTR-1 is not recorded, so there is nothing to compare it with.
    match api.gstr1a_tables(&gstin, november()).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("not recorded"), "{}", u.reason),
        Outcome::Value(t) => panic!("{t:?}"),
    }
    // Rule 59(1), proviso: only before GSTR-3B of the period is filed.
    ok(api.mark_gstr3b_filed(&gstin, october(), date!(2026 - 11 - 20)));
    match api.gstr1a_tables(&gstin, october()).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("Rule 59(1)"), "{}", u.reason),
        Outcome::Value(t) => panic!("{t:?}"),
    }
}
